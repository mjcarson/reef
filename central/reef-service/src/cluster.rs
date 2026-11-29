//! A shoal cluster's first start, which reef sends, and the check a store makes before it uses
//! one
//!
//! A fresh cluster places no tablet until an admin sends `Initialize` once every member has
//! joined, and takes no conditional write, which is every object's commit, until its wire
//! version is activated. `reef-serve initialize` sends both, as shoaladm does, signed in as
//! reef's user, which must be one of the cluster's `admins`. A store opened over a cluster that
//! isn't initialized is refused, naming that command, rather than failing at its first write.

use shoal::Shoal;
use shoal::serde_json::Value;
use shoal::shared::identity::NodeId;
use shoal::shared::protocol::PROTOCOL_VERSION;
use shoal::shared::protocol::admin::{AdminError, AdminKind, AdminOutcome, AdminRequest};
use shoal::shared::protocol::error::ErrorCode;
use shoal::uuid::Uuid;
use std::time::{Duration, Instant};
use tracing::instrument;

use crate::conf::Conf;
use crate::schema::ReefClient;

/// How long `initialize` waits for every member to join
const JOIN_TIMEOUT: Duration = Duration::from_secs(120);

/// How long an admin change is retried while the control group elects
const ELECTION_RIDE: Duration = Duration::from_secs(30);

/// How long `initialize` waits for the cluster to admit writes once it is initialized
const WRITES_TIMEOUT: Duration = Duration::from_secs(60);

/// How long to wait between two reads of a cluster that isn't there yet
const POLL_PAUSE: Duration = Duration::from_millis(250);

/// What `initialize` found and did
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Initialized {
    /// The members tablets are placed over, in placement order, each by its client address
    pub nodes: Vec<String>,
    /// Whether the cluster was initialized before this asked
    pub already: bool,
    /// Whether this activated the cluster's wire version
    pub activated: bool,
}

/// One member of a cluster, as its `Members` read lists it
#[derive(Debug, Clone)]
struct Member {
    /// The node
    node: NodeId,
    /// Where clients reach it
    client: String,
    /// Whether it is joining, up or down
    health: String,
}

/// Initializes the cluster reef's config names, then activates its wire version
///
/// Waits for `nodes` members to be up, sends `Initialize` over them in the order reef's config
/// lists their addresses, activates the wire version this build speaks, and waits for the
/// cluster to admit writes. A cluster initialized already is only activated if it needs it.
///
/// # Arguments
///
/// * `conf` - reef's config, whose `[shoal]` keys name the members and reef's user
/// * `nodes` - How many members to place tablets over, else as many as `shoal.address` lists
/// * `say` - Where to say what it is waiting on and what it did
#[instrument(name = "cluster::initialize", skip_all, err(Debug))]
pub async fn initialize(
    conf: &Conf,
    nodes: Option<usize>,
    say: &mut (dyn FnMut(&str) + Send),
) -> anyhow::Result<Initialized> {
    // a cluster is reached by its members' addresses
    if !conf.shoal.is_external() {
        anyhow::bail!(
            "{} names no cluster: set it to the cluster's members' client addresses",
            conf.key("shoal.address")
        );
    }
    let wanted = nodes.unwrap_or(conf.shoal.address.len());
    if wanted == 0 {
        anyhow::bail!("a cluster is initialized over at least one node");
    }
    // connect as reef's user, which must be one of the cluster's admins to change it
    let client = crate::client::connect_to(conf).await?;
    // wait for every member, unless an earlier initialize placed them already
    let (placed, already) = match joined(&client, conf, wanted, say).await? {
        Some(members) => (members, false),
        None => {
            say("shoal's cluster is initialized already");
            (Vec::new(), true)
        }
    };
    // place the tablets over them, once
    if !already {
        let order = placed
            .iter()
            .map(|member| member.client.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        say(&format!(
            "initializing over {} nodes: {order}",
            placed.len()
        ));
        let ids = placed.iter().map(|member| member.node).collect();
        change(&client, conf, AdminKind::Initialize { nodes: ids }).await?;
    }
    // activate the wire version this build speaks, which a conditional write needs
    let activated = activated_wire(&client).await? < u64::from(PROTOCOL_VERSION);
    if activated {
        say(&format!("activating wire version {PROTOCOL_VERSION}"));
        change(
            &client,
            conf,
            AdminKind::Activate {
                wire: PROTOCOL_VERSION,
            },
        )
        .await?;
    }
    // and wait until the cluster admits a write
    admits_writes(&client, say).await?;
    say("shoal's cluster admits writes");
    Ok(Initialized {
        nodes: placed.into_iter().map(|member| member.client).collect(),
        already,
        activated,
    })
}

/// Refuses a cluster that isn't initialized and activated, returning how many members it has
///
/// A standalone node has no cluster to administer, and is ready as it is: it counts as none.
///
/// # Arguments
///
/// * `client` - A client of the node or the cluster
/// * `conf` - reef's config, to name the addresses in a message
#[instrument(name = "cluster::refuse_uninitialized", skip_all, err(Debug))]
pub(crate) async fn refuse_uninitialized(
    client: &Shoal<ReefClient>,
    conf: &Conf,
) -> anyhow::Result<usize> {
    // a standalone node answers no readiness, and needs no initializing
    let Some(readiness) = read(client, AdminKind::Readiness).await? else {
        return Ok(0);
    };
    let at = conf.shoal.address.join(", ");
    // a cluster places no tablet before it is initialized, so reef writes nothing into it
    if !readiness["data"]["initialized"].as_bool().unwrap_or(false) {
        anyhow::bail!(
            "shoal's cluster at {at} isn't initialized: once every node has joined, run \
             `reef-serve initialize` as reef's user, which signs in as one of the cluster's admins"
        );
    }
    // and takes no conditional write below the wire version this build speaks
    let members = read(client, AdminKind::Members)
        .await?
        .ok_or_else(|| anyhow::anyhow!("shoal's cluster at {at} answered no members"))?;
    let activated = members["wire"]["activated"].as_u64().unwrap_or(0);
    if activated < u64::from(PROTOCOL_VERSION) {
        anyhow::bail!(
            "shoal's cluster at {at} has wire version {activated} activated, below the \
             {PROTOCOL_VERSION} reef speaks: run `reef-serve initialize`, which activates it"
        );
    }
    // a cluster short of a quorum is said, but reef starts, since its members may come back
    if let Some((have, need)) = shortfall(&readiness) {
        tracing::warn!(
            have,
            need,
            "shoal: the cluster doesn't admit writes, with too few members up"
        );
    }
    Ok(listed(&members).len())
}

/// Waits for `wanted` members to be up, returning them in the order reef's config lists their
/// addresses, or `None` if the cluster is initialized already
///
/// # Arguments
///
/// * `client` - A client of the cluster
/// * `conf` - reef's config, whose addresses order the members
/// * `wanted` - How many members to wait for
/// * `say` - Where to say who is still missing
async fn joined(
    client: &Shoal<ReefClient>,
    conf: &Conf,
    wanted: usize,
    say: &mut (dyn FnMut(&str) + Send),
) -> anyhow::Result<Option<Vec<Member>>> {
    let started = Instant::now();
    // what was last said, so a wait says each change once
    let mut last = String::new();
    loop {
        // a standalone node has no cluster to initialize
        let readiness = read(client, AdminKind::Readiness).await?.ok_or_else(|| {
            anyhow::anyhow!(
                "{} is a standalone node: give each node a `cluster` section, node 0 with \
                 `bootstrap: true` and the rest with `seeds` naming its control port",
                conf.shoal.address.join(", ")
            )
        })?;
        // an initialized cluster has nothing left to wait for
        if readiness["data"]["initialized"].as_bool().unwrap_or(false) {
            return Ok(None);
        }
        // the members that are up, in the order the config lists their addresses
        let members = read(client, AdminKind::Members)
            .await?
            .map(|members| listed(&members))
            .unwrap_or_default();
        let mut up: Vec<Member> = members
            .into_iter()
            .filter(|member| member.health == "up")
            .collect();
        up.sort_by_key(|member| ranked(&member.client, &conf.shoal.address));
        if up.len() >= wanted {
            up.truncate(wanted);
            return Ok(Some(up));
        }
        // still waiting: say who is up, once each time it changes
        let now = format!(
            "{} of {wanted} members up: {}",
            up.len(),
            up.iter()
                .map(|member| member.client.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
        if now != last {
            say(&now);
            last = now;
        }
        if started.elapsed() > JOIN_TIMEOUT {
            anyhow::bail!(
                "only {} of {wanted} members were up after {}s: start the rest, each seeding \
                 from node 0's control port, or pass `--nodes` for fewer",
                up.len(),
                JOIN_TIMEOUT.as_secs()
            );
        }
        tokio::time::sleep(POLL_PAUSE).await;
    }
}

/// Where an address stands in reef's list of them, the ones it doesn't list last
///
/// A member's client address is the one it advertises, so it is matched as written.
///
/// # Arguments
///
/// * `client` - A member's client address
/// * `addresses` - The addresses reef's config lists
fn ranked(client: &str, addresses: &[String]) -> usize {
    addresses
        .iter()
        .position(|address| address == client)
        .unwrap_or(addresses.len())
}

/// Sends an admin change, retried under one operation id while the control group elects
///
/// A change refused `StaleVersion` is sent again against the version read now; one refused
/// `NotLeader` or `Unavailable`, or not answered, is sent again after a pause.
///
/// # Arguments
///
/// * `client` - A client of the cluster, signed in as one of its admins
/// * `conf` - reef's config, to name reef's user in a refusal
/// * `kind` - The change to send
async fn change(client: &Shoal<ReefClient>, conf: &Conf, kind: AdminKind) -> anyhow::Result<()> {
    let name = kind.name();
    // one operation id across every try, so a resend is answered as the first was
    let op = Uuid::new_v4();
    let started = Instant::now();
    loop {
        // the version the change is judged against, as a member serves it now
        let version = read(client, AdminKind::Members)
            .await?
            .and_then(|members| members["version"].as_u64())
            .unwrap_or(0);
        let request = AdminRequest {
            op,
            expected_version: version,
            kind: kind.clone(),
        };
        let retry = match client.admin(&request).await {
            // applied now, or before under this op
            Ok(response) => match response.outcome {
                Ok(AdminOutcome::Applied { .. } | AdminOutcome::Repeated { .. }) => return Ok(()),
                Ok(other) => anyhow::bail!("shoal's {name} answered {other:?}"),
                Err(error) => match error.code() {
                    // a cluster moving under the request, or electing, is asked again
                    ErrorCode::StaleVersion | ErrorCode::NotLeader | ErrorCode::Unavailable => {
                        refusal(&error)
                    }
                    // another initialize got there first, which leaves what this wanted
                    ErrorCode::AlreadyInitialized => return Ok(()),
                    // only an admin changes a cluster
                    ErrorCode::Unauthorized => anyhow::bail!(
                        "shoal refused {name} for {}: name that user in node 0's \
                         `cluster.admins`, and sign in as it with {} and {}",
                        user(conf),
                        conf.key("shoal.user"),
                        conf.key("shoal.password_file")
                    ),
                    _ => anyhow::bail!("shoal refused {name}: {}", refusal(&error)),
                },
            },
            // a connection lost as a member steps down is tried again too
            Err(error) => format!("{error:?}"),
        };
        if started.elapsed() > ELECTION_RIDE {
            anyhow::bail!(
                "shoal's {name} was not applied in {}s: {retry}",
                ELECTION_RIDE.as_secs()
            );
        }
        tokio::time::sleep(POLL_PAUSE).await;
    }
}

/// The user reef signs in to shoal as, for a message
///
/// # Arguments
///
/// * `conf` - reef's config
fn user(conf: &Conf) -> String {
    match &conf.shoal.user {
        Some(user) => format!("`{user}`"),
        None => "a client that signs in as nobody".to_string(),
    }
}

/// An admin refusal as a person reads it
///
/// # Arguments
///
/// * `error` - What the cluster refused with
fn refusal(error: &AdminError) -> String {
    format!("{} ({:?})", error.msg, error.code())
}

/// The wire version the cluster has activated
///
/// # Arguments
///
/// * `client` - A client of the cluster
async fn activated_wire(client: &Shoal<ReefClient>) -> anyhow::Result<u64> {
    // the members' read carries it
    let members = read(client, AdminKind::Members)
        .await?
        .ok_or_else(|| anyhow::anyhow!("shoal answered no members"))?;
    Ok(members["wire"]["activated"].as_u64().unwrap_or(0))
}

/// Waits for the cluster to admit a default write
///
/// # Arguments
///
/// * `client` - A client of the cluster
/// * `say` - Where to say what it is short of
async fn admits_writes(
    client: &Shoal<ReefClient>,
    say: &mut (dyn FnMut(&str) + Send),
) -> anyhow::Result<()> {
    let started = Instant::now();
    let mut last = None;
    loop {
        // a readiness with no shortfall admits writes
        let readiness = read(client, AdminKind::Readiness)
            .await?
            .ok_or_else(|| anyhow::anyhow!("shoal answered no readiness"))?;
        let Some(short) = shortfall(&readiness) else {
            return Ok(());
        };
        // say what it is short of, once each time that changes
        if last != Some(short) {
            say(&format!(
                "waiting for writes: {} members up of the {} a write needs",
                short.0, short.1
            ));
            last = Some(short);
        }
        if started.elapsed() > WRITES_TIMEOUT {
            anyhow::bail!(
                "shoal's cluster admitted no write in {}s, with {} members up of the {} a write \
                 needs",
                WRITES_TIMEOUT.as_secs(),
                short.0,
                short.1
            );
        }
        tokio::time::sleep(POLL_PAUSE).await;
    }
}

/// How many members are up, and how many a write needs, if a default write isn't admitted
///
/// # Arguments
///
/// * `readiness` - A `Readiness` read
fn shortfall(readiness: &Value) -> Option<(u64, u64)> {
    // `Ok` admits, and `Err` says what it has and needs
    let writes = &readiness["data"]["default_writes"];
    if writes.get("Ok").is_some() {
        return None;
    }
    let err = &writes["Err"];
    Some((
        err["have"].as_u64().unwrap_or(0),
        err["need"].as_u64().unwrap_or(0),
    ))
}

/// The members a `Members` read lists, in node order
///
/// # Arguments
///
/// * `members` - A `Members` read
fn listed(members: &Value) -> Vec<Member> {
    members["members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|member| {
            // a member's identity and its client address are its record's
            let record = &member["record"];
            let node = shoal::serde_json::from_value(record["node"].clone()).ok()?;
            Some(Member {
                node,
                client: record["client"].as_str().unwrap_or_default().to_string(),
                health: member["health"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect()
}

/// Sends one admin read, or answers `None` from a node in no cluster
///
/// # Arguments
///
/// * `client` - A client of the node or the cluster
/// * `kind` - The read to send
async fn read(client: &Shoal<ReefClient>, kind: AdminKind) -> anyhow::Result<Option<Value>> {
    let name = kind.name();
    let request = AdminRequest {
        op: Uuid::new_v4(),
        expected_version: 0,
        kind,
    };
    let response = client
        .admin(&request)
        .await
        .map_err(|error| anyhow::anyhow!("shoal's {name}: {error:?}"))?;
    match response.outcome {
        Ok(AdminOutcome::Read(value)) => Ok(Some(value)),
        Ok(other) => anyhow::bail!("shoal's {name} answered {other:?}"),
        // a standalone node says it has no cluster to administer
        Err(error) if standalone(&error) => Ok(None),
        Err(error) => anyhow::bail!("shoal's {name}: {}", refusal(&error)),
    }
}

/// Whether an admin refusal is a standalone node's, which has no cluster to administer
///
/// # Arguments
///
/// * `error` - What the node refused with
fn standalone(error: &AdminError) -> bool {
    // the shard answers before any control thread could, with this message alone
    error.code() == ErrorCode::Unavailable && error.msg.contains("not a cluster member")
}

#[cfg(test)]
mod tests {
    use super::{listed, ranked, shortfall};
    use shoal::serde_json::json;

    /// A readiness admits writes with `Ok`, and says what it has and needs with `Err`
    #[test]
    fn a_shortfall_is_read_from_readiness() {
        // admitted
        let ready = json!({"data": {"initialized": true, "default_writes": {"Ok": null}}});
        assert_eq!(shortfall(&ready), None);
        // and one up of the two a quorum of three needs
        let short = json!({"data": {"default_writes": {"Err": {"have": 1, "need": 2}}}});
        assert_eq!(shortfall(&short), Some((1, 2)));
    }

    /// Members are read from their records, and ordered as reef's config lists their addresses
    #[test]
    fn members_are_read_and_ordered_by_the_config() {
        // two members, the second listed first in the config
        let members = json!({"members": [
            {"health": "up", "record": {"node": "00000000-0000-0000-0000-000000000001",
                                        "client": "127.0.0.1:2"}},
            {"health": "joining", "record": {"node": "00000000-0000-0000-0000-000000000002",
                                             "client": "127.0.0.1:1"}},
            {"health": "up", "record": {"node": "not an id", "client": "127.0.0.1:3"}},
        ]});
        let read = listed(&members);
        // a record with no identity is passed over
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].health, "up");
        assert_eq!(read[1].client, "127.0.0.1:1");
        // the config's order, an address it doesn't list last
        let addresses = vec!["127.0.0.1:1".to_string(), "127.0.0.1:2".to_string()];
        assert_eq!(ranked("127.0.0.1:1", &addresses), 0);
        assert_eq!(ranked("127.0.0.1:2", &addresses), 1);
        assert_eq!(ranked("127.0.0.1:9", &addresses), 2);
    }
}
