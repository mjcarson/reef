//! A three-node shoal cluster of reef's schema for one case, each member a process of its own
//! (C52)
//!
//! A member is this test binary run again as its `member_process` test, which reads the
//! `shoal.yml` the fixture wrote, starts a pool over reef's schema, says its client address and
//! serves until its stdin closes. Node 0 bootstraps the cluster and the others seed from its
//! control port, each signing its clients in with reef's user as the cluster's admin, as
//! `reef-shoal/shoal.cluster.example.yml` has it. The fixture then initializes the cluster with
//! the code `reef-serve initialize` runs. Every port comes from a block below the ephemeral floor,
//! so no outbound connection takes one, and a member started again over its directory comes back
//! at the same addresses.

use reef_service::Conf;
use std::io::{BufRead, BufReader};
#[cfg(feature = "embedded")]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// The variable a member reads its config's path from
pub const MEMBER_VAR: &str = "REEF_CLUSTER_MEMBER";

/// The test a member runs as, at the root of the test binary
pub const MEMBER_TEST: &str = "member_process";

/// The line a member prints, followed by its client address, once every shard answers
const READY_LINE: &str = "REEF_MEMBER_SERVING";

/// How long a member may take to say it is serving
const READY_TIMEOUT: Duration = Duration::from_secs(60);

/// How many members a cluster has
pub const MEMBERS: usize = 3;

/// The user reef signs in as, which the cluster's admins name
pub const USER: &str = "reef";

/// That user's password
const PASSWORD: &str = "a cluster case's password";

/// The first port the fixture hands out: above shoal's own fixture's block, which starts at
/// 28000, and below the ephemeral floor
const BASE_PORT: u16 = 30_000;

/// The ephemeral floor assumed when the kernel doesn't say
const DEFAULT_EPHEMERAL_FLOOR: u16 = 32_768;

/// The next port to hand out
static NEXT_PORT: AtomicU16 = AtomicU16::new(BASE_PORT);

/// The first port the kernel hands out as an outbound connection's local end
fn ephemeral_floor() -> u16 {
    // the file holds the floor, then the ceiling
    std::fs::read_to_string("/proc/sys/net/ipv4/ip_local_port_range")
        .ok()
        .and_then(|range| range.split_whitespace().next()?.parse().ok())
        .unwrap_or(DEFAULT_EPHEMERAL_FLOOR)
}

/// Hands out the next port of the block, passing over one something else on this host holds
fn next_port() -> anyhow::Result<u16> {
    loop {
        let port = NEXT_PORT.fetch_add(1, Ordering::SeqCst);
        // a port in the ephemeral range can be an outbound connection's, which a listener can't
        // bind over
        if port >= ephemeral_floor() {
            anyhow::bail!("the cluster fixture's ports reached the ephemeral floor at {port}");
        }
        // the number is the reservation, once a plain bind says nothing holds it
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return Ok(port);
        }
    }
}

/// The ports one member binds
#[derive(Debug, Clone, Copy)]
struct Ports {
    /// Where clients reach it
    client: u16,
    /// Where data peers reach it
    data: u16,
    /// Where control peers reach it
    control: u16,
}

impl Ports {
    /// Three ports of the block
    fn next() -> anyhow::Result<Ports> {
        Ok(Ports {
            client: next_port()?,
            data: next_port()?,
            control: next_port()?,
        })
    }
}

/// One member: its config, and its process while it runs
pub struct Member {
    /// The member's config, which a start reads
    conf: PathBuf,
    /// Its client address
    pub addr: String,
    /// Its process, while it runs
    child: Option<Child>,
    /// Its stdin, whose closing stops it cleanly
    stdin: Option<ChildStdin>,
    /// Hears the address it says it serves on, once
    ready: Option<Receiver<String>>,
}

impl Member {
    /// Starts the member's process over its config, without waiting for it
    fn spawn(&mut self) -> anyhow::Result<()> {
        // this test binary again, as its member test alone
        let mut child = Command::new(std::env::current_exe()?)
            .args([MEMBER_TEST, "--exact", "--ignored", "--nocapture"])
            .env(MEMBER_VAR, &self.conf)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| anyhow::anyhow!("a member's stdout is piped"))?;
        // read its output on a thread of its own, which keeps draining it after the ready line
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(addr) = line.strip_prefix(READY_LINE) {
                    let _ = tx.send(addr.trim().to_string());
                }
            }
        });
        self.stdin = child.stdin.take();
        self.child = Some(child);
        self.ready = Some(rx);
        Ok(())
    }

    /// Waits for the member to say it serves, at the address its config names
    fn ready(&mut self) -> anyhow::Result<()> {
        let rx = self
            .ready
            .take()
            .ok_or_else(|| anyhow::anyhow!("the member at {} was never started", self.addr))?;
        // the address it bound, which its config fixed
        let said = match rx.recv_timeout(READY_TIMEOUT) {
            Ok(said) => said,
            Err(error) => {
                self.kill();
                anyhow::bail!("the member at {} never said it served: {error}", self.addr);
            }
        };
        anyhow::ensure!(
            said == self.addr,
            "the member meant for {} serves at {said}",
            self.addr
        );
        Ok(())
    }

    /// Kills the member as a crash would, with SIGKILL, and reaps it
    fn kill(&mut self) {
        // nothing more is said to it
        self.stdin = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A three-node cluster of reef's schema, initialized, and the config reef connects to it with
///
/// Dropping it kills every member.
pub struct Cluster {
    /// The members, node 0 the one that bootstrapped the cluster
    pub members: Vec<Member>,
    /// reef's config: every member's address, signed in as reef's user
    pub conf: Conf,
}

impl Cluster {
    /// Starts a fresh cluster over a directory, initializes it, and names it in reef's config
    ///
    /// # Arguments
    ///
    /// * `dir` - The case's own directory, which holds every member's config and data
    #[cfg(feature = "embedded")]
    pub async fn start(dir: &Path) -> anyhow::Result<Cluster> {
        // reef's user's password, in the file reef reads it from
        let password = dir.join("password");
        std::fs::write(&password, format!("{PASSWORD}\n"))?;
        // every member's ports first, since each joiner seeds from node 0's control port
        let ports = (0..MEMBERS)
            .map(|_| Ports::next())
            .collect::<anyhow::Result<Vec<_>>>()?;
        let cores = member_cores()?;
        let mut members = Vec::with_capacity(MEMBERS);
        for (index, own) in ports.iter().enumerate() {
            let conf = write_member(dir, index, *own, ports[0].control, &cores)?;
            members.push(Member {
                conf,
                addr: format!("127.0.0.1:{}", own.client),
                child: None,
                stdin: None,
                ready: None,
            });
        }
        let mut cluster = Cluster {
            members,
            conf: Conf::default(),
        };
        // node 0 first, which mints the cluster the others join
        cluster.members[0].spawn()?;
        cluster.members[0].ready()?;
        // then the joiners, together
        for member in &mut cluster.members[1..] {
            member.spawn()?;
        }
        for member in &mut cluster.members[1..] {
            member.ready()?;
        }
        // reef's config: every member, signed in as reef's user
        cluster.conf.shoal.address = cluster
            .members
            .iter()
            .map(|member| member.addr.clone())
            .collect();
        cluster.conf.shoal.user = Some(USER.to_string());
        cluster.conf.shoal.password_file = Some(password);
        // and the cluster initialized over all three, as `reef-serve initialize` does it
        let mut say = |line: &str| eprintln!("cluster: {line}");
        reef_service::cluster::initialize(&cluster.conf, Some(MEMBERS), &mut say).await?;
        Ok(cluster)
    }

    /// Kills a member as a crash would, with nothing flushed
    ///
    /// # Arguments
    ///
    /// * `index` - The member's place, node 0 first
    pub fn kill(&mut self, index: usize) {
        self.members[index].kill();
    }

    /// Starts a member again over its directory, at the same addresses, and waits for it to serve
    ///
    /// # Arguments
    ///
    /// * `index` - The member's place, node 0 first
    pub fn restart(&mut self, index: usize) -> anyhow::Result<()> {
        // a member still running is killed first, as a supervisor restarting it would
        let member = &mut self.members[index];
        member.kill();
        member.spawn()?;
        member.ready()
    }
}

impl Drop for Cluster {
    /// Kills every member, since a case's data is wiped by its next run anyway
    fn drop(&mut self) {
        for member in &mut self.members {
            member.kill();
        }
    }
}

/// The physical cores members run on, and every core a member keeps off the rest of
#[cfg(feature = "embedded")]
struct Cores {
    /// Each member's core, by its place, and that core's first cpu, for its control thread
    chosen: Vec<(usize, usize)>,
    /// Every physical core this machine has
    all: Vec<usize>,
}

/// The physical core each member's shard and control thread run on, and every core there is
///
/// Each member gets a core of its own, off cpu 0's, wrapping round on a machine with fewer.
#[cfg(feature = "embedded")]
fn member_cores() -> anyhow::Result<Cores> {
    use std::collections::BTreeMap;
    // every cpu shoal could pin to, by the physical core it is on
    let every = shoal::server::conf::Resources::default()
        .cores(4096)
        .cpus()
        .map_err(|error| anyhow::anyhow!("reading this machine's cpus: {error:?}"))?;
    let mut cores: BTreeMap<usize, usize> = BTreeMap::new();
    for location in every.iter() {
        // each core's first cpu, where its member's control thread runs
        cores.entry(location.core).or_insert(location.cpu);
    }
    let all: Vec<usize> = cores.keys().copied().collect();
    // the lowest core, cpu 0's, left alone where there is another
    let offered: Vec<(usize, usize)> = cores
        .iter()
        .skip(usize::from(cores.len() > 1))
        .map(|(core, cpu)| (*core, *cpu))
        .collect();
    anyhow::ensure!(
        !offered.is_empty(),
        "this machine has no core to run a member on"
    );
    // one for each member, round again if there are fewer
    let chosen = (0..MEMBERS)
        .map(|index| offered[index % offered.len()])
        .collect();
    Ok(Cores { chosen, all })
}

/// Writes one member's config: one shard on a core of its own, signing reef's user in
///
/// # Arguments
///
/// * `dir` - The case's directory, under which the member's config and data go
/// * `index` - The member's place, node 0 the one that bootstraps the cluster
/// * `ports` - The member's ports
/// * `seed` - Node 0's control port, which every other member seeds from
/// * `cores` - Each member's core and that core's first cpu, and every core there is
#[cfg(feature = "embedded")]
fn write_member(
    dir: &Path,
    index: usize,
    ports: Ports,
    seed: u16,
    cores: &Cores,
) -> anyhow::Result<PathBuf> {
    // the member's own directory, its data in it, off tmpfs
    let own = dir.join(format!("member-{index}"));
    let data = own.join("data");
    std::fs::create_dir_all(&data)?;
    // its shard and its control thread on its own core, every other core kept off
    let (core, cpu) = cores.chosen[index];
    let excluded = cores
        .all
        .iter()
        .filter(|other| **other != core)
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    // node 0 mints the cluster and sets its policy; every other member joins it
    let role = match index {
        0 => format!("  bootstrap: true\n  admins: [\"{USER}\"]\n"),
        _ => format!("  seeds: [\"127.0.0.1:{seed}\"]\n"),
    };
    let yml = format!(
        "resources:\n  cores: 1\n  memory: \"256MiB\"\n  exclude_cores: [{excluded}]\n\
         networking:\n  interface: \"127.0.0.1\"\n  port: {client}\n\
         auth:\n  required: true\n  users:\n    {USER}:\n      password: \"{PASSWORD}\"\n\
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
         \x20 control_core: {cpu}\n  control_core_shared: true\n",
        client = ports.client,
        data = data.display(),
        data_port = ports.data,
        control = ports.control,
    );
    let path = own.join("shoal.yml");
    std::fs::write(&path, yml)?;
    Ok(path)
}

/// Serves as a cluster member, if this process was started as one, until its stdin closes
///
/// A run of the test binary that isn't a member's returns at once.
#[cfg(feature = "embedded")]
pub fn serve_member() {
    use std::io::{Read, Write};
    use std::sync::mpsc::RecvTimeoutError;
    // a run that isn't a member's has nothing to do
    let Some(path) = std::env::var_os(MEMBER_VAR) else {
        return;
    };
    // the member's config, read as reef-shoal reads one
    let path = PathBuf::from(path);
    let conf = shoal::Conf::from_file(path.to_str().expect("a member's config is a utf-8 path"))
        .expect("a member's config is read");
    // every shard and the control plane, answering
    let mut pool =
        shoal::ShoalPool::<reef_service::schema::Reef>::start(conf).expect("a member starts");
    let addr = pool.ready(READY_TIMEOUT).expect("a member is ready");
    // said, for the fixture reading this process's output
    println!("{READY_LINE} {addr}");
    std::io::stdout()
        .flush()
        .expect("a member's stdout is flushed");
    // hold it up until stdin closes, which the fixture's end or death does
    let (closed_tx, closed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut sink = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut sink);
        let _ = closed_tx.send(());
    });
    loop {
        // a dead shard ends the member, as it ends a node
        if let Some((shard, error)) = pool.failure() {
            panic!("a member's shard {shard} died: {error:?}");
        }
        match closed.recv_timeout(Duration::from_millis(250)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    // stop every shard and the control plane
    pool.exit().expect("a member stops cleanly");
}
