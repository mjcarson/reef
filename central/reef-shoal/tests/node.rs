//! reef-shoal as an external node: started the way a user would, and reached by reef-service
//!
//! Each test runs the binary cargo built for these tests over a data directory of its own, under
//! cargo's target dir rather than a tmpfs `/tmp`.

// an in-process pool's open nests futures past the compiler's default depth
#![recursion_limit = "256"]

use reef_service::{Conf, Mode, Store};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// The line a node prints, followed by its address, once every shard answers
const READY_LINE: &str = "SHOAL_NODE_SERVING";

/// How long a node may take to say it is serving
const READY_TIMEOUT: Duration = Duration::from_secs(60);

/// A fresh directory for one test
///
/// # Arguments
///
/// * `name` - The test's name
fn fresh(name: &str) -> PathBuf {
    // wipe what an earlier run left
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("an old test directory is removed");
    }
    std::fs::create_dir_all(&dir).expect("the test directory is made");
    dir
}

/// Writes a node's config: one shard on an ephemeral loopback port, its data in `data`
///
/// # Arguments
///
/// * `dir` - The directory to write `shoal.yml` in
/// * `data` - The node's data directory
fn write_conf(dir: &Path, data: &Path) -> PathBuf {
    // shoal's data paths are written out in full, since `SHOAL_*` can't reach a nested key
    let yml = format!(
        "resources:\n  cores: 1\n  memory: \"256MiB\"\n\
         networking:\n  interface: \"127.0.0.1\"\n  port: 0\n\
         storage:\n  default:\n    filesystem:\n\
         \x20     latency_sensitive:\n        path: \"{data}\"\n\
         \x20     throughput_sensitive:\n        path: \"{data}\"\n\
         \x20 pools:\n    attachments: {{class: ssd, redundancy: {{replicas: 1}}, inline: 8MiB}}\n\
         \x20   models: {{class: ssd, redundancy: {{replicas: 1}}, inline: 8MiB}}\n\
         \x20 buckets:\n    Attachments: {{pool: attachments}}\n    Models: {{pool: models}}\n",
        data = data.display()
    );
    let path = dir.join("shoal.yml");
    std::fs::write(&path, yml).expect("the node's config is written");
    path
}

/// A node this test started, stopped with SIGTERM when it is done with
struct Node {
    /// The node's process
    child: Child,
    /// The address it serves on
    addr: String,
}

impl Node {
    /// Starts reef-shoal over a config and waits for it to say it is serving
    ///
    /// # Arguments
    ///
    /// * `conf` - The node's `shoal.yml`
    fn start(conf: &Path) -> Node {
        // the binary cargo built for these tests, its output read for the ready line
        let mut child = Command::new(env!("CARGO_BIN_EXE_reef-shoal"))
            .arg("serve")
            .arg("--conf")
            .arg(conf)
            .stdout(Stdio::piped())
            .spawn()
            .expect("reef-shoal starts");
        let stdout = child.stdout.take().expect("the node's stdout is piped");
        // read its output on a thread of its own, which keeps draining it after the ready line
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(addr) = line.strip_prefix(READY_LINE) {
                    let _ = tx.send(addr.trim().to_string());
                }
            }
        });
        // and wait for the address it serves on
        let addr = match rx.recv_timeout(READY_TIMEOUT) {
            Ok(addr) => addr,
            Err(error) => {
                let _ = child.kill();
                panic!("reef-shoal never said it was serving: {error}");
            }
        };
        Node { child, addr }
    }

    /// Stops the node as a supervisor would, and says whether it stopped cleanly
    fn stop(mut self) -> bool {
        // SIGTERM, which shoal's node program answers by stopping every shard
        let pid = libc::pid_t::try_from(self.child.id()).expect("a pid fits a pid_t");
        // SAFETY: signalling a child process this test started and has not yet reaped
        unsafe { libc::kill(pid, libc::SIGTERM) };
        self.child.wait().expect("the node is reaped").success()
    }
}

/// Lists a plan, puts a node in it, and gets the node back through the store
///
/// # Arguments
///
/// * `store` - The store to round-trip through
async fn round_trip(store: &Store) -> anyhow::Result<()> {
    use reef_service::{NodeWrite, Put};
    // a project, for the repo these tests are in, and a plan of it to put into
    store
        .add_project(
            "reef",
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")),
            &reef_api::NOBODY,
        )
        .await?;
    let plan = reef_model::PlanName::new("reef", "round-trip")?;
    anyhow::ensure!(
        store.add_plan(&plan, &reef_api::NOBODY).await?,
        "a fresh store already listed the plan"
    );
    // a new node goes in at version 1
    let mut node = NodeWrite::new("C57", 0);
    node.body = "Round-tripped.".to_string();
    let put = store.put(&plan, node.clone(), None).await?;
    anyhow::ensure!(
        put == Put::Applied { version: 1 },
        "the put came back {put:?}"
    );
    // and comes back as it was written
    let got = store
        .get(&plan, "C57")
        .await?
        .ok_or_else(|| anyhow::anyhow!("the node put was not got"))?;
    anyhow::ensure!(
        got.spec == node.spec && got.body == node.body,
        "read back {got:?}"
    );
    // and a cast attached to it reads back through the node's bucket, as its config binds it
    let cast = b"{\"version\": 2, \"width\": 20, \"height\": 4}\n[0.1, \"o\", \"hi\"]\n";
    let c57 = plan.node("C57")?;
    store
        .put_attachment(&c57, "run.cast", cast, &reef_api::NOBODY)
        .await?;
    let (_, bytes) = store
        .attachment(&c57, "run.cast")
        .await?
        .ok_or_else(|| anyhow::anyhow!("the cast attached was not read"))?;
    anyhow::ensure!(bytes == cast, "read back {bytes:?}");
    Ok(())
}

/// With an external node configured, the same build round-trips through `reef-shoal`
#[tokio::test(flavor = "multi_thread")]
async fn external_round_trip() -> anyhow::Result<()> {
    // a node over a fresh directory, started as a user would start one
    let dir = fresh("node-external");
    let data = dir.join("data");
    std::fs::create_dir_all(&data)?;
    let node = Node::start(&write_conf(&dir, &data));
    // reef's config names it, so the store connects rather than starting a pool
    let mut conf = Conf::default();
    conf.shoal.address = vec![node.addr.clone()];
    let store = Store::open(&conf).await?;
    assert_eq!(store.mode(), Mode::External);
    // a row goes in and comes back out
    let tripped = round_trip(&store).await;
    // closing the store leaves the node up, so it is stopped either way
    store.close().await?;
    assert!(node.stop(), "reef-shoal did not stop cleanly on SIGTERM");
    tripped
}

/// A tmpfs data dir is refused before shoal starts, and the node prints what to change
#[test]
fn tmpfs_data_dir_prints_what_to_change() {
    // a data directory that doesn't exist, under the first tmpfs this host mounts
    let uid = unsafe { libc::getuid() };
    let tmpfs = [
        PathBuf::from("/dev/shm"),
        PathBuf::from("/tmp"),
        PathBuf::from(format!("/run/user/{uid}")),
    ]
    .into_iter()
    .find(|dir| matches!(reef_service::checks::in_memory_fs(dir), Ok(Some(_))))
    .expect("this test needs a tmpfs at /dev/shm, /tmp or /run/user/$UID");
    let data = tmpfs.join(format!("reef-shoal-test-{}", std::process::id()));
    let conf = write_conf(&fresh("node-tmpfs"), &data);
    // the node is started as a user would start it
    let output = Command::new(env!("CARGO_BIN_EXE_reef-shoal"))
        .arg("serve")
        .arg("--conf")
        .arg(&conf)
        .output()
        .expect("reef-shoal runs");
    let stderr = String::from_utf8_lossy(&output.stderr);
    eprintln!("{stderr}");
    // it refuses, before shoal makes the directory
    assert_eq!(
        output.status.code(),
        Some(2),
        "reef-shoal didn't refuse a tmpfs data dir"
    );
    assert!(!data.exists(), "the refused data directory was made");
    // saying why, and naming the key to change in the file it is set in
    assert!(stderr.contains("on tmpfs"), "{stderr}");
    assert!(
        stderr.contains("`storage.default.filesystem.latency_sensitive.path`"),
        "{stderr}"
    );
    assert!(stderr.contains(&conf.display().to_string()), "{stderr}");
}

/// The first port a cluster's nodes bind: below the ephemeral floor, so no outbound connection
/// takes one, and above the store suite's cluster block, which starts at 30000
const CLUSTER_BASE_PORT: u16 = 31_000;

/// The next port a cluster's node binds
static NEXT_PORT: std::sync::atomic::AtomicU16 =
    std::sync::atomic::AtomicU16::new(CLUSTER_BASE_PORT);

/// Hands out the next port of the block, passing over one something else on this host holds
fn next_port() -> u16 {
    loop {
        let port = NEXT_PORT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        assert!(
            port < 32_768,
            "the cluster's ports reached the ephemeral floor"
        );
        // the number is the reservation, once a plain bind says nothing holds it
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
}

/// The PEM files a cluster's nodes serve their clients over TLS with, and the authority reef
/// trusts them by
struct Minted {
    /// The nodes' certificate, signed by the authority, naming 127.0.0.1
    cert: PathBuf,
    /// Its private key
    key: PathBuf,
    /// The authority's certificate, for `shoal.ca`
    ca: PathBuf,
}

/// Mints an authority, and a certificate it signs for `localhost` and `127.0.0.1`
///
/// # Arguments
///
/// * `dir` - The directory the three PEM files are written in
fn minted(dir: &Path) -> anyhow::Result<Minted> {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair};
    // an authority of the test's own
    let mut ca_params = CertificateParams::new(Vec::<String>::new())?;
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, "reef-shoal's test CA");
    let ca_key = KeyPair::generate()?;
    let ca = ca_params.self_signed(&ca_key)?;
    // the nodes' certificate, for the address reef connects to
    let params = CertificateParams::new(vec!["localhost".to_string(), "127.0.0.1".to_string()])?;
    let key = KeyPair::generate()?;
    let cert = params.signed_by(&key, &ca, &ca_key)?;
    // each as a PEM file of its own
    let minted = Minted {
        cert: dir.join("cert.pem"),
        key: dir.join("key.pem"),
        ca: dir.join("ca.pem"),
    };
    std::fs::write(&minted.cert, cert.pem())?;
    std::fs::write(&minted.key, key.serialize_pem())?;
    std::fs::write(&minted.ca, ca.pem())?;
    Ok(minted)
}

/// Writes a cluster node's config: one shard, its clients signed in over TLS, as
/// shoal.cluster.example.yml has it on loopback
///
/// # Arguments
///
/// * `dir` - The test's directory, under which the node's config and data go
/// * `index` - The node's place, node 0 the one that bootstraps the cluster
/// * `ports` - Its client, data and control ports
/// * `seed` - Node 0's control port, which every other node seeds from
/// * `tls` - The certificate it serves its clients
fn write_cluster_conf(
    dir: &Path,
    index: usize,
    ports: [u16; 3],
    seed: u16,
    tls: &Minted,
) -> PathBuf {
    // the node's own directory, its data in it
    let own = dir.join(format!("node-{index}"));
    let data = own.join("data");
    std::fs::create_dir_all(&data).expect("the node's data directory is made");
    // node 0 mints the cluster and names reef's user its admin; every other node joins it
    let role = match index {
        0 => "  bootstrap: true\n  admins: [\"reef\"]\n".to_string(),
        _ => format!("  seeds: [\"127.0.0.1:{seed}\"]\n"),
    };
    let yml = format!(
        "resources:\n  cores: 1\n  memory: \"256MiB\"\n\
         networking:\n  interface: \"127.0.0.1\"\n  port: {client}\n\
         \x20 tls:\n    cert: \"{cert}\"\n    key: \"{key}\"\n\
         auth:\n  required: true\n  users:\n    reef:\n      password: \"a node test's password\"\n\
         storage:\n  default:\n    filesystem:\n\
         \x20     latency_sensitive:\n        path: \"{data}\"\n\
         \x20     throughput_sensitive:\n        path: \"{data}\"\n\
         \x20 pools:\n    attachments: {{class: ssd, redundancy: {{replicas: 1}}, inline: 8MiB}}\n\
         \x20   models: {{class: ssd, redundancy: {{replicas: 1}}, inline: 8MiB}}\n\
         \x20 buckets:\n    Attachments: {{pool: attachments}}\n    Models: {{pool: models}}\n\
         cluster:\n{role}\
         \x20 port: {data_port}\n  control_port: {control}\n\
         \x20 replication_factor: 3\n  control_voters: 3\n\
         \x20 primary_failover_after: \"1s\"\n\
         \x20 control_core_shared: true\n",
        client = ports[0],
        data_port = ports[1],
        control = ports[2],
        cert = tls.cert.display(),
        key = tls.key.display(),
        data = data.display(),
    );
    let path = own.join("shoal.yml");
    std::fs::write(&path, yml).expect("the node's config is written");
    path
}

/// Three reef-shoal nodes signing their clients in over TLS are initialized by
/// `reef-serve initialize`'s code and serve the store, and a store opened before that is told
/// to initialize them (C52)
#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_of_reef_shoal_nodes_serves_the_store() -> anyhow::Result<()> {
    let dir = fresh("node-cluster");
    // an authority, and the certificate every node serves its clients
    let tls = minted(&dir)?;
    // reef's user's password, in the file reef reads it from
    let password = dir.join("password");
    std::fs::write(&password, "a node test's password\n")?;
    // three nodes' ports, the others seeding from node 0's control port
    let ports: Vec<[u16; 3]> = (0..3)
        .map(|_| [next_port(), next_port(), next_port()])
        .collect();
    let mut nodes = Vec::new();
    for (index, own) in ports.iter().enumerate() {
        let conf = write_cluster_conf(&dir, index, *own, ports[0][2], &tls);
        // reef-shoal's checks pass a member that signs in, with an admin, on loopback
        let problems = reef_service::checks::check_file(&conf)?;
        assert!(
            problems.iter().all(|problem| !problem.fatal),
            "{problems:?}"
        );
        // started as a user would, node 0 first
        nodes.push(Node::start(&conf));
    }
    // reef's config: every node, signed in over TLS
    let mut conf = Conf::default();
    conf.shoal.address = nodes.iter().map(|node| node.addr.clone()).collect();
    conf.shoal.user = Some("reef".to_string());
    conf.shoal.password_file = Some(password);
    conf.shoal.ca = Some(tls.ca.clone());
    // a store opened before the cluster is initialized is told how to initialize it
    let tripped = async {
        match Store::open(&conf).await {
            Ok(_) => anyhow::bail!("a store opened over a cluster that isn't initialized"),
            Err(error) => {
                let said = format!("{error:#}");
                anyhow::ensure!(said.contains("reef-serve initialize"), "{said}");
            }
        }
        // initialized over every node, as `reef-serve initialize` does it
        let mut said = Vec::new();
        let mut say = |line: &str| said.push(line.to_string());
        let done = reef_service::cluster::initialize(&conf, None, &mut say).await?;
        anyhow::ensure!(
            done.nodes == conf.shoal.address && !done.already && done.activated,
            "{done:?} {said:?}"
        );
        // and again, which changes nothing
        let again = reef_service::cluster::initialize(&conf, None, &mut |_| {}).await?;
        anyhow::ensure!(again.already && !again.activated, "{again:?}");
        // the store opens over it, and a row goes in and comes back out
        let store = Store::open(&conf).await?;
        anyhow::ensure!(store.mode() == Mode::External, "{:?}", store.mode());
        let tripped = round_trip(&store).await;
        store.close().await?;
        tripped
    }
    .await;
    // every node stopped either way
    for node in nodes {
        assert!(
            node.stop(),
            "a cluster's reef-shoal did not stop cleanly on SIGTERM"
        );
    }
    tripped
}

/// The cluster example passes reef-shoal's checks, warning of nothing it doesn't mean to
#[test]
fn the_cluster_example_passes_reef_shoals_checks() {
    // the file as shipped, beside this crate's manifest
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("shoal.cluster.example.yml");
    let problems = reef_service::checks::check_file(&example).expect("the example is read");
    // nothing fatal: it signs reef in, names it an admin, and binds the attachments' bucket
    assert!(
        problems.iter().all(|problem| !problem.fatal),
        "{problems:?}"
    );
    // and nothing about TLS, which it serves to clients and peers alike
    assert!(
        problems
            .iter()
            .all(|problem| !problem.what.contains("unencrypted")),
        "{problems:?}"
    );
}
