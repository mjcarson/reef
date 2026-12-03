//! reef's config: where shoal is, or how to run it in this process
//!
//! The config is a TOML file, read from `$REEF_CONFIG`, else `$XDG_CONFIG_HOME/reef/config.toml`,
//! else `~/.config/reef/config.toml`. A default path with no file there means every default; a
//! path named by `$REEF_CONFIG` or by a caller must exist. `reef_api::config` finds it, so the
//! CLI, which reads `[api]`'s `address`, `url`, `ca` and `certs` alone, finds the same file.
//!
//! ```toml
//! [shoal]
//! # an external node, served by `reef-shoal`, or a cluster's members, tried in order; unset
//! # starts shoal in this process
//! address = ["10.0.0.1:12000", "10.0.0.2:12000", "10.0.0.3:12000"]
//! # the user reef signs in to a cluster as, and the file its password is read from
//! user = "reef"
//! password_file = "/etc/reef/shoal-password"
//! # the authority over the nodes' client certificates, which turns TLS to shoal on, and the
//! # name to ask for if it isn't the address's host
//! ca = "/etc/reef/shoal-ca.pem"
//! server_name = "shoal.example"
//! # the in-process pool's data, absolute and off tmpfs
//! data = "/home/me/.local/share/reef/shoal"
//! # how many shards the in-process pool runs, each on a core of its own
//! cores = 2
//! # the physical cores its shards keep off, both threads of each, such as a benchmark's
//! exclude_cores = [0, 1, 2, 3]
//! # each shard's memory budget
//! memory = "256MiB"
//!
//! [api]
//! # where the JSON API listens over HTTPS: a loopback address, for this host alone
//! address = "127.0.0.1:12180"
//! # where reef keeps the CA it makes and the certificate that CA signs, which the loopback port
//! # serves, and `[api.tls]` too unless it names one; the CLI on this host trusts that CA
//! certs = "/home/me/.local/share/reef/certs"
//! # names reef's own certificate covers beside localhost, its loopback addresses and the host's
//! names = ["reef.example", "10.0.0.5"]
//! # where a client on another host reaches the service, and a root it trusts for its cert; the
//! # CLI reads these two, and the service leaves them be
//! url = "https://reef.example:12443"
//! ca = "/home/me/.config/reef/ca.pem"
//!
//! [api.tls]
//! # where the JSON API listens for other hosts too, over HTTPS
//! address = "0.0.0.0:12443"
//! # the certificate chain and its private key, as PEM, else reef's own
//! cert = "/etc/reef/fullchain.pem"
//! key = "/etc/reef/privkey.pem"
//!
//! [remotes]
//! # where the clones of projects registered by their git URLs are kept, absolute
//! clones = "/home/me/.local/share/reef/clones"
//! # how often every one of them is fetched, in seconds, minutes or hours; `0s` never
//! fetch_every = "5m"
//! # the hosts a remote may be cloned from; unset or empty, any
//! hosts = ["github.com", "git.example"]
//! # the key private remotes' tokens are sealed under, absolute, kept apart from shoal's data
//! token_key = "/home/me/.local/share/reef/token.key"
//!
//! [client]
//! # the `reef` central reef hands its users, stamped; unset, the release's own `bin/reef`
//! reef = "/opt/reef/current/bin/reef"
//! # whether a stamped `reef` reading this file updates itself: the CLI's alone, left be here
//! update = true
//!
//! [search]
//! # whether a search finds by meaning too, fusing bge-small-en-v1.5's ranking with BM25's
//! semantic = true
//! # the directory bge-small's three files are imported from, absolute, for a host with no
//! # network; unset, they are fetched from Hugging Face once and kept in shoal
//! model = "/srv/models/bge-small-en-v1.5"
//! ```

use serde::Deserialize;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The environment variable naming reef's config file, which `reef-api` shares with clients
pub use reef_api::config::CONFIG_VAR;

/// reef's config
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Conf {
    /// How reef reaches shoal
    pub shoal: ShoalSettings,
    /// Where the JSON API is served
    pub api: ApiSettings,
    /// The sign-in key reef reads only to refuse it turned off
    pub auth: AuthSettings,
    /// Where projects registered by their git URLs are cloned, and how often they are fetched
    pub remotes: RemoteSettings,
    /// The `reef` this service hands its users, and whether a client updates itself
    pub client: ClientSettings,
    /// Whether a search finds by meaning too, and where its model comes from (C178)
    pub search: SearchSettings,
    /// The file this was read from, if one was
    #[serde(skip)]
    pub source: Option<PathBuf>,
}

/// How reef reaches shoal: an external node or a cluster's members, or a pool it starts itself
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShoalSettings {
    /// An external node's address, or a cluster's members', tried in order; none starts a pool
    /// in this process
    ///
    /// Written as one address or a list of them, each `host:port`.
    #[serde(deserialize_with = "one_or_many")]
    pub address: Vec<String>,
    /// The user reef signs in to shoal as, named with `password_file`
    pub user: Option<String>,
    /// The file holding that user's password, so the config itself holds none
    pub password_file: Option<PathBuf>,
    /// The authority over the nodes' client certificates, as PEM, which turns TLS to shoal on
    pub ca: Option<PathBuf>,
    /// The name to ask a node's certificate for, if it isn't the address's host
    pub server_name: Option<String>,
    /// The in-process pool's data directory, or the default under `$XDG_DATA_HOME`
    pub data: Option<PathBuf>,
    /// How many shards the in-process pool runs
    pub cores: usize,
    /// The physical cores the in-process pool's shards keep off, both threads of each
    ///
    /// shoal reads the machine's cpus from sysfs rather than the process's affinity mask, so
    /// this, not `taskset` or a unit's `CPUAffinity=`, is what moves the shards.
    pub exclude_cores: Vec<usize>,
    /// Each in-process shard's memory budget, such as `256MiB`
    pub memory: String,
}

impl Default for ShoalSettings {
    /// In-process, with two shards of 256 MiB each on any core, its data in the default directory
    fn default() -> Self {
        ShoalSettings {
            address: Vec::new(),
            user: None,
            password_file: None,
            ca: None,
            server_name: None,
            data: None,
            cores: 2,
            exclude_cores: Vec::new(),
            memory: "256MiB".to_string(),
        }
    }
}

impl ShoalSettings {
    /// Whether these name shoal for reef to connect to, rather than a pool to start
    pub fn is_external(&self) -> bool {
        !self.address.is_empty()
    }
}

/// Reads `[shoal] address` as one address or a list of them, refusing a list of none
///
/// # Arguments
///
/// * `deserializer` - What the key's value is read from
fn one_or_many<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    /// The two ways the key may be written
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        /// One node, standalone or a cluster's member
        One(String),
        /// Several of a cluster's members, tried in order
        Many(Vec<String>),
    }
    // either way, a list
    let addresses = match Written::deserialize(deserializer)? {
        Written::One(address) => vec![address],
        Written::Many(addresses) => addresses,
    };
    // and a list of none names no node, which leaving the key out says plainly
    if addresses.is_empty() {
        return Err(serde::de::Error::custom(
            "lists no address: name a node's, or leave the key out to start shoal in this process",
        ));
    }
    Ok(addresses)
}

/// Where the JSON API is served
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApiSettings {
    /// The address it listens on over HTTPS, which must be a loopback one
    pub address: SocketAddr,
    /// Where reef keeps the CA it makes and the certificate that CA signs, else the default
    /// under `$XDG_DATA_HOME`
    pub certs: Option<PathBuf>,
    /// The names reef's own certificate covers beside localhost, its loopback addresses and the
    /// host's own name
    pub names: Vec<String>,
    /// Where it listens for other hosts too, if anywhere
    pub tls: Option<TlsSettings>,
    /// Where a client on another host reaches the service: the CLI's alone, left be here
    pub url: Option<String>,
    /// A root a client trusts the service's certificate by: the CLI's alone, left be here
    pub ca: Option<PathBuf>,
}

/// Where the JSON API listens for other hosts, and the certificate it serves there
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsSettings {
    /// The address it listens on, which may be any
    pub address: SocketAddr,
    /// The certificate chain, as PEM, the server's own first, else reef's own
    #[serde(default)]
    pub cert: Option<PathBuf>,
    /// The certificate's private key, as PEM, named with `cert`
    #[serde(default)]
    pub key: Option<PathBuf>,
}

/// The sign-in key a config from before every central reef asked its callers to sign in may hold
///
/// Every caller signs in, on loopback too, and nothing turns that off. So `required = true`
/// is read and changes nothing, and `required = false` is refused as the config is loaded,
/// rather than leaving a server its admin believes open asking for a sign-in.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthSettings {
    /// Whether every caller must sign in, which `false` can no longer turn off
    pub required: Option<bool>,
}

/// Where projects registered by their git URLs are cloned, and how often they are fetched
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RemoteSettings {
    /// The directory every clone is kept in, or the default under `$XDG_DATA_HOME`
    pub clones: Option<PathBuf>,
    /// How often every remote project is fetched, such as `5m`, or `0s` for never
    pub fetch_every: String,
    /// The hosts a remote may be cloned from, or empty for any
    pub hosts: Vec<String>,
    /// The file holding the key remote projects' tokens are sealed under, or the default beside
    /// shoal's data (C159)
    pub token_key: Option<PathBuf>,
}

/// The `reef` the service hands its users, and whether a client reading this file updates itself
///
/// A client and the service may read one file, as on the service's own host, so the table holds
/// the keys of both, and each leaves the other's be.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClientSettings {
    /// The stamped `reef` to serve, else `bin/reef` in the release this service runs from
    pub reef: Option<PathBuf>,
    /// Whether a stamped `reef` updates itself from the service it calls: the CLI's alone
    pub update: bool,
}

/// Whether a search finds by meaning too, and where its model's files come from (C178)
///
/// The model's files are kept in shoal, so every service over a cluster reads one copy. The
/// first service to find none fetches them from Hugging Face at a pinned revision, or reads
/// them from `model` on a host with no network, and keeps them there.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchSettings {
    /// Whether a search fuses bge-small-en-v1.5's ranking with BM25's
    pub semantic: bool,
    /// The directory the model's files are imported from, rather than Hugging Face
    pub model: Option<PathBuf>,
}

impl Default for SearchSettings {
    /// By meaning too, its model fetched from Hugging Face once
    fn default() -> Self {
        SearchSettings {
            semantic: true,
            model: None,
        }
    }
}

impl Default for ClientSettings {
    /// The release's own `reef`, and a client that updates itself
    fn default() -> Self {
        ClientSettings {
            reef: None,
            update: true,
        }
    }
}

impl Default for RemoteSettings {
    /// Clones in the default directory, each fetched every five minutes, from any host
    fn default() -> Self {
        RemoteSettings {
            clones: None,
            fetch_every: "5m".to_string(),
            hosts: Vec::new(),
            token_key: None,
        }
    }
}

impl Default for ApiSettings {
    /// Localhost, at the port reef's clients look for it on, with reef's own certificate in the
    /// default directory, and no listener for other hosts
    fn default() -> Self {
        ApiSettings {
            address: reef_api::DEFAULT_ADDRESS
                .parse()
                .expect("reef-api's default address is an address"),
            certs: None,
            names: Vec::new(),
            tls: None,
            url: None,
            ca: None,
        }
    }
}

impl Conf {
    /// Loads reef's config
    ///
    /// # Arguments
    ///
    /// * `path` - The file to read, or `None` for `$REEF_CONFIG` or the default path
    pub fn load(path: Option<&Path>) -> anyhow::Result<Conf> {
        // the file named, which must exist, else the default path's, if a file is there
        let Some(path) = reef_api::config::locate(path)? else {
            return Ok(Conf::default());
        };
        // read and parse it, saying which file was wrong
        let text = std::fs::read_to_string(&path)
            .map_err(|error| anyhow::anyhow!("reading {}: {error}", path.display()))?;
        let mut conf: Conf = toml::from_str(&text)
            .map_err(|error| anyhow::anyhow!("parsing {}: {error}", path.display()))?;
        conf.source = Some(path);
        // a config turning sign-in off is refused before anything is served
        conf.refuse_sign_in_off()?;
        // as is a shoal key nothing would read, or one missing its other half
        conf.check_shoal()?;
        // an interval that can't be read is said now, rather than once the service is up
        conf.fetch_every()?;
        // as is a model directory named from wherever the service happens to start
        conf.check_search()?;
        Ok(conf)
    }

    /// Refuses a `[search]` model directory that isn't absolute, naming the key to change
    pub fn check_search(&self) -> anyhow::Result<()> {
        // a directory named from the root, whatever the service's cwd
        if let Some(dir) = &self.search.model
            && !dir.is_absolute()
        {
            anyhow::bail!(
                "{} is {}, which is not absolute: name the directory from the root",
                self.key("search.model"),
                dir.display()
            );
        }
        Ok(())
    }

    /// Refuses `[shoal]` keys that can't be used as written, naming the key to change
    ///
    /// An address must name its port, a user comes with the file holding its password, and a
    /// user, a password file, an authority or a server name is read only by a store that
    /// connects to shoal, so each needs `shoal.address`. A server name is asked for over TLS
    /// alone, so it needs `shoal.ca`.
    pub fn check_shoal(&self) -> anyhow::Result<()> {
        let shoal = &self.shoal;
        // every address names its port, as a node's client port is never guessed
        for address in &shoal.address {
            let port = address
                .rsplit_once(':')
                .and_then(|(host, port)| (!host.is_empty()).then_some(port));
            if port.and_then(|port| port.parse::<u16>().ok()).is_none() {
                anyhow::bail!(
                    "{} names `{address}`, which is no `host:port`: write each node's client \
                     address and port, such as `10.0.0.1:12000`",
                    self.key("shoal.address")
                );
            }
        }
        // a user signs in with a password, and a password is some user's
        match (&shoal.user, &shoal.password_file) {
            (Some(_), None) => anyhow::bail!(
                "{} is set, but {} isn't: name the file holding the user's password",
                self.key("shoal.user"),
                self.key("shoal.password_file")
            ),
            (None, Some(_)) => anyhow::bail!(
                "{} is set, but {} isn't: name the user the password is for",
                self.key("shoal.password_file"),
                self.key("shoal.user")
            ),
            _ => {}
        }
        // each of these is read only to connect to shoal, which an in-process pool never is
        let connecting = [
            ("shoal.user", shoal.user.is_some()),
            ("shoal.password_file", shoal.password_file.is_some()),
            ("shoal.ca", shoal.ca.is_some()),
            ("shoal.server_name", shoal.server_name.is_some()),
        ];
        if !shoal.is_external()
            && let Some((key, _)) = connecting.iter().find(|(_, set)| *set)
        {
            anyhow::bail!(
                "{} is set, but {} isn't, so shoal runs in this process and nothing reads it: set \
                 the address of the node or cluster to connect to, or take the key out",
                self.key(key),
                self.key("shoal.address")
            );
        }
        // and a server name is what TLS asks a certificate for
        if shoal.server_name.is_some() && shoal.ca.is_none() {
            anyhow::bail!(
                "{} is set, but {} isn't, and only TLS asks for a name: name the authority over \
                 the nodes' certificates, or take the name out",
                self.key("shoal.server_name"),
                self.key("shoal.ca")
            );
        }
        Ok(())
    }

    /// Refuses a config that turns sign-in off, naming the key to take out
    ///
    /// Every central reef asks its callers to sign in, so `[auth] required = false` can't be
    /// honoured, and a server that started anyway would refuse callers its admin meant to let in.
    fn refuse_sign_in_off(&self) -> anyhow::Result<()> {
        // only a false one is refused: true, or the key left out, is how reef runs anyway
        if self.auth.required == Some(false) {
            anyhow::bail!(
                "{} is false, but every central reef asks its callers to sign in: take the key \
                 out, and add the first user with `reef user add NAME` from this host",
                self.key("auth.required")
            );
        }
        Ok(())
    }

    /// Where reef's config is read from when nothing names it
    ///
    /// `$XDG_CONFIG_HOME/reef/config.toml`, else `~/.config/reef/config.toml`, or `None` with
    /// neither variable set.
    pub fn default_path() -> Option<PathBuf> {
        // the one place reef's clients look too
        reef_api::config::default_path()
    }

    /// The in-process pool's data directory: the one configured, else the default
    ///
    /// The default is `$XDG_DATA_HOME/reef/shoal`, else `~/.local/share/reef/shoal`.
    pub fn data_dir(&self) -> anyhow::Result<PathBuf> {
        // a configured directory wins
        if let Some(dir) = &self.shoal.data {
            return Ok(dir.clone());
        }
        // else reef's directory in XDG's data home
        Ok(self.data_home("shoal.data")?.join("shoal"))
    }

    /// The directory remote projects' clones are kept in: the one configured, else the default
    ///
    /// The default sits beside shoal's: `$XDG_DATA_HOME/reef/clones`, else
    /// `~/.local/share/reef/clones`. A clone's path is kept with its project, so one configured
    /// must be absolute.
    pub fn clones_dir(&self) -> anyhow::Result<PathBuf> {
        // a configured directory wins, if it names one place whatever the service's cwd
        if let Some(dir) = &self.remotes.clones {
            if !dir.is_absolute() {
                anyhow::bail!(
                    "{} is {}, which is not absolute: name the directory from the root",
                    self.key("remotes.clones"),
                    dir.display()
                );
            }
            return Ok(dir.clone());
        }
        // else reef's directory in XDG's data home
        Ok(self.data_home("remotes.clones")?.join("clones"))
    }

    /// The file holding the key remote projects' tokens are sealed under: the one configured,
    /// else the default (C159)
    ///
    /// The default sits beside shoal's data but outside it, so no backup of the store, external
    /// node or cluster's disk holds it: `$XDG_DATA_HOME/reef/token.key`, else
    /// `~/.local/share/reef/token.key`. One configured must be absolute.
    pub fn token_key_path(&self) -> anyhow::Result<PathBuf> {
        // a configured file wins, if it names one place whatever the service's cwd
        if let Some(path) = &self.remotes.token_key {
            if !path.is_absolute() {
                anyhow::bail!(
                    "{} is {}, which is not absolute: name the file from the root",
                    self.key("remotes.token_key"),
                    path.display()
                );
            }
            return Ok(path.clone());
        }
        // else a file in reef's directory in XDG's data home
        Ok(self.data_home("remotes.token_key")?.join("token.key"))
    }

    /// The directory reef keeps its own CA and certificate in: the one configured, else the
    /// default, `$XDG_DATA_HOME/reef/certs`, else `~/.local/share/reef/certs`, where the CLI on
    /// this host looks for the CA too
    pub fn certs_dir(&self) -> anyhow::Result<PathBuf> {
        // a configured directory wins
        if let Some(dir) = &self.api.certs {
            return Ok(dir.clone());
        }
        // else reef's directory in XDG's data home, as reef's clients find it
        Ok(self.data_home("api.certs")?.join("certs"))
    }

    /// How often every remote project is fetched, or `None` if never
    pub fn fetch_every(&self) -> anyhow::Result<Option<Duration>> {
        // a number and its unit, refused with the key to change
        let every = parse_every(&self.remotes.fetch_every).ok_or_else(|| {
            anyhow::anyhow!(
                "{} is `{}`, which is not an interval: write a whole number of seconds, minutes \
                 or hours, such as `30s`, `5m` or `1h`, or `0s` for never",
                self.key("remotes.fetch_every"),
                self.remotes.fetch_every
            )
        })?;
        // nothing between fetches is never fetching
        Ok(Some(every).filter(|every| !every.is_zero()))
    }

    /// reef's own directory in XDG's data home, else in its default under the home directory
    ///
    /// # Arguments
    ///
    /// * `key` - The key that would name a directory instead, for the message if there is none
    fn data_home(&self, key: &str) -> anyhow::Result<PathBuf> {
        // XDG's data home, else its default under the home directory, as reef's clients find it
        reef_api::config::data_home().ok_or_else(|| {
            anyhow::anyhow!(
                "no data directory for reef: set {}, or `XDG_DATA_HOME` or `HOME`",
                self.key(key)
            )
        })
    }

    /// Names a key and the file it is set in, for a message that says what to change
    ///
    /// # Arguments
    ///
    /// * `key` - The key's dotted name, such as `shoal.data`
    pub fn key(&self, key: &str) -> String {
        // the file this was read from, else the one a new config would be read from
        match self.source.clone().or_else(Self::default_path) {
            Some(file) => format!("`{key}` in {}", file.display()),
            None => format!("`{key}` in reef's config (`${CONFIG_VAR}`)"),
        }
    }
}

/// Reads an interval written as a whole number and a unit: `s`, `m` or `h`
///
/// A bare `0` is no interval at all. Returns `None` for anything else.
///
/// # Arguments
///
/// * `text` - The interval as written, such as `5m`
fn parse_every(text: &str) -> Option<Duration> {
    // nothing at all needs no unit
    let text = text.trim();
    if text == "0" {
        return Some(Duration::ZERO);
    }
    // the digits, then the unit they count
    let digits = text.find(|c: char| !c.is_ascii_digit())?;
    let (count, unit) = text.split_at(digits);
    let count: u64 = count.parse().ok()?;
    let seconds = match unit {
        "s" => count,
        "m" => count.checked_mul(60)?,
        "h" => count.checked_mul(60 * 60)?,
        _ => return None,
    };
    Some(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::{Conf, parse_every};
    use std::time::Duration;

    /// A config sets each key it names and leaves the rest at their defaults
    #[test]
    fn keys_override_defaults() {
        // a config naming two keys
        let conf: Conf = toml::from_str("[shoal]\naddress = \"127.0.0.1:12100\"\ncores = 4\n")
            .expect("the config parses");
        // keeps both, and every default it didn't name
        assert_eq!(conf.shoal.address, ["127.0.0.1:12100"]);
        assert_eq!(conf.shoal.cores, 4);
        assert_eq!(conf.shoal.memory, "256MiB");
        assert_eq!(conf.shoal.data, None);
        assert!(conf.shoal.exclude_cores.is_empty());
        // the API listens on localhost unless told otherwise
        assert_eq!(conf.api.address.to_string(), reef_api::DEFAULT_ADDRESS);
    }

    /// The in-process pool keeps off no core unless the config lists some
    #[test]
    fn exclude_cores_lists_physical_cores() {
        // nothing said is every core
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert!(conf.shoal.exclude_cores.is_empty());
        // and a list, those cores alone
        let conf: Conf =
            toml::from_str("[shoal]\ncores = 1\nexclude_cores = [0, 1, 2]\n").expect("it parses");
        assert_eq!(conf.shoal.exclude_cores, [0, 1, 2]);
        // a core is a count, so a negative one is refused
        let parsed = toml::from_str::<Conf>("[shoal]\nexclude_cores = [-1]\n");
        assert!(parsed.is_err(), "a negative core was read");
    }

    /// Sign-in can't be turned off: true is read and changes nothing, and false is refused
    #[test]
    fn sign_in_cant_be_turned_off() {
        // nothing said is how reef runs
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert_eq!(conf.auth.required, None);
        conf.refuse_sign_in_off().expect("no key is refused");
        // true is read, and passes
        let conf: Conf = toml::from_str("[auth]\nrequired = true\n").expect("it parses");
        assert_eq!(conf.auth.required, Some(true));
        conf.refuse_sign_in_off().expect("true is refused");
        // false is refused as the file is loaded, naming the key and the file
        let dir = std::env::temp_dir().join(format!("reef-conf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let file = dir.join("config.toml");
        std::fs::write(&file, "[auth]\nrequired = false\n").expect("the config is written");
        let refused = Conf::load(Some(&file)).expect_err("false was read");
        let said = refused.to_string();
        assert!(
            said.contains(&format!("`auth.required` in {}", file.display())),
            "the refusal names no key: {said}"
        );
        assert!(
            said.contains("reef user add"),
            "the refusal says no way on: {said}"
        );
        std::fs::remove_dir_all(&dir).ok();
        // a key the service doesn't know is still refused
        let parsed = toml::from_str::<Conf>("[auth]\nrequried = true\n");
        assert!(parsed.is_err(), "a misspelt key was read");
    }

    /// The API's address is read as an address, and one that isn't is refused
    #[test]
    fn api_address_parses() {
        // an IPv6 loopback address and port
        let conf: Conf = toml::from_str("[api]\naddress = \"[::1]:9000\"\n").expect("it parses");
        assert!(conf.api.address.ip().is_loopback());
        assert_eq!(conf.api.address.port(), 9000);
        // a host name is not an address
        let parsed = toml::from_str::<Conf>("[api]\naddress = \"localhost:9000\"\n");
        assert!(parsed.is_err(), "a host name was read as an address");
    }

    /// Other hosts' listener is off unless `[api.tls]` names an address, and serves the
    /// certificate it names, else reef's own, kept where `[api] certs` says
    #[test]
    fn the_wide_listener_names_its_certificate_or_takes_reefs_own() {
        // nothing said is this host's loopback port alone, with reef's own certificate kept in
        // the default directory
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert!(conf.api.tls.is_none());
        assert!(conf.api.certs.is_none() && conf.api.names.is_empty());
        // all said, other hosts served the certificate named, beside the loopback port
        let text = "[api]\naddress = \"127.0.0.1:12180\"\nurl = \"https://reef.example:12443\"\n\
                    ca = \"/etc/reef/ca.pem\"\ncerts = \"/var/lib/reef/certs\"\n\
                    names = [\"reef.example\"]\n\n[api.tls]\naddress = \"0.0.0.0:12443\"\n\
                    cert = \"/etc/reef/cert.pem\"\nkey = \"/etc/reef/key.pem\"\n";
        let conf: Conf = toml::from_str(text).expect("it parses");
        let tls = conf.api.tls.clone().expect("other hosts were named");
        assert_eq!(tls.address.to_string(), "0.0.0.0:12443");
        assert_eq!(
            tls.cert.as_deref(),
            Some(std::path::Path::new("/etc/reef/cert.pem"))
        );
        assert_eq!(
            tls.key.as_deref(),
            Some(std::path::Path::new("/etc/reef/key.pem"))
        );
        assert_eq!(
            conf.certs_dir().unwrap(),
            std::path::Path::new("/var/lib/reef/certs")
        );
        assert_eq!(conf.api.names, ["reef.example"]);
        // the client's keys are read, so one file serves both
        assert_eq!(conf.api.url.as_deref(), Some("https://reef.example:12443"));
        assert_eq!(conf.api.ca, Some("/etc/reef/ca.pem".into()));
        // an address alone serves reef's own certificate there too
        let conf: Conf =
            toml::from_str("[api.tls]\naddress = \"0.0.0.0:1\"\n").expect("an address parses");
        let tls = conf.api.tls.expect("other hosts were named");
        assert!(tls.cert.is_none() && tls.key.is_none());
        // a misspelt key is refused
        let parsed = toml::from_str::<Conf>(
            "[api.tls]\naddress = \"0.0.0.0:1\"\ncert = \"c\"\nkey = \"k\"\nkye = \"k\"\n",
        );
        assert!(parsed.is_err(), "a misspelt key was read");
    }

    /// The client served is the release's own unless `[client] reef` names one, and the CLI's
    /// key is read beside it, so one file serves both
    #[test]
    fn the_client_is_the_releases_unless_named() {
        // nothing said is the release's own, and a client that updates itself
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert_eq!(conf.client.reef, None);
        assert!(conf.client.update);
        // both said, as a host that serves its users a client and updates its own by hand
        let conf: Conf =
            toml::from_str("[client]\nreef = \"/opt/reef/bin/reef\"\nupdate = false\n")
                .expect("it parses");
        assert_eq!(conf.client.reef, Some("/opt/reef/bin/reef".into()));
        assert!(!conf.client.update);
        // a misspelt key is refused
        let parsed = toml::from_str::<Conf>("[client]\nupdates = false\n");
        assert!(parsed.is_err(), "a misspelt key was read");
    }

    /// Remotes come from any host unless `[remotes] hosts` lists some
    #[test]
    fn remote_hosts_default_to_any() {
        // nothing said is any host
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert!(conf.remotes.hosts.is_empty());
        // and a list, those alone
        let conf: Conf = toml::from_str("[remotes]\nhosts = [\"github.com\", \"git.example\"]\n")
            .expect("it parses");
        assert_eq!(conf.remotes.hosts, ["github.com", "git.example"]);
    }

    /// `[shoal] address` names one node or a cluster's members, and a key reef can't use as
    /// written is refused, naming it
    #[test]
    fn shoal_keys_name_one_node_or_a_cluster() {
        // nothing said starts shoal in this process
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert!(!conf.shoal.is_external());
        conf.check_shoal().expect("the defaults are refused");
        // one address is one node
        let conf: Conf =
            toml::from_str("[shoal]\naddress = \"127.0.0.1:12100\"\n").expect("it parses");
        assert!(conf.shoal.is_external());
        assert_eq!(conf.shoal.address, ["127.0.0.1:12100"]);
        conf.check_shoal().expect("one address is refused");
        // and a list, a cluster's members in order, with a user, a password, an authority and a
        // name to ask for
        let text = "[shoal]\naddress = [\"10.0.0.1:12000\", \"shoal.example:12000\"]\n\
                    user = \"reef\"\npassword_file = \"/etc/reef/shoal-password\"\n\
                    ca = \"/etc/reef/shoal-ca.pem\"\nserver_name = \"shoal.example\"\n";
        let conf: Conf = toml::from_str(text).expect("it parses");
        assert_eq!(
            conf.shoal.address,
            ["10.0.0.1:12000", "shoal.example:12000"]
        );
        assert_eq!(conf.shoal.user.as_deref(), Some("reef"));
        assert_eq!(
            conf.shoal.password_file,
            Some("/etc/reef/shoal-password".into())
        );
        assert_eq!(conf.shoal.ca, Some("/etc/reef/shoal-ca.pem".into()));
        assert_eq!(conf.shoal.server_name.as_deref(), Some("shoal.example"));
        conf.check_shoal().expect("a cluster is refused");
        // a list of none names no node
        let parsed = toml::from_str::<Conf>("[shoal]\naddress = []\n");
        assert!(parsed.is_err(), "a list of no addresses was read");
        // each refusal names its key
        let refused = |text: &str, key: &str| {
            let conf: Conf = toml::from_str(text).expect("it parses");
            let said = conf
                .check_shoal()
                .expect_err(&format!("`{text}` was used"))
                .to_string();
            assert!(said.contains(&format!("`{key}`")), "{key} unnamed: {said}");
        };
        // an address with no port
        refused("[shoal]\naddress = \"10.0.0.1\"\n", "shoal.address");
        refused(
            "[shoal]\naddress = [\"10.0.0.1:12000\", \":12000\"]\n",
            "shoal.address",
        );
        // a user with no password, or a password with no user
        refused(
            "[shoal]\naddress = \"10.0.0.1:1\"\nuser = \"reef\"\n",
            "shoal.password_file",
        );
        refused(
            "[shoal]\naddress = \"10.0.0.1:1\"\npassword_file = \"/p\"\n",
            "shoal.user",
        );
        // a key only a connection reads, with no address to connect to
        refused(
            "[shoal]\nuser = \"reef\"\npassword_file = \"/p\"\n",
            "shoal.address",
        );
        refused("[shoal]\nca = \"/ca.pem\"\n", "shoal.ca");
        // and a name to ask for with no TLS to ask it over
        refused(
            "[shoal]\naddress = \"10.0.0.1:1\"\nserver_name = \"shoal.example\"\n",
            "shoal.ca",
        );
    }

    /// A misspelled key is refused rather than ignored
    #[test]
    fn unknown_keys_refused() {
        // `adress` is not a key
        let parsed = toml::from_str::<Conf>("[shoal]\nadress = \"127.0.0.1:12100\"\n");
        assert!(parsed.is_err(), "a misspelled key was accepted");
    }

    /// Remote projects are fetched every five minutes unless the config says otherwise
    #[test]
    fn fetch_every_reads_its_unit() {
        // the default
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert_eq!(conf.fetch_every().unwrap(), Some(Duration::from_secs(300)));
        // each unit, and zero for never
        assert_eq!(parse_every("30s"), Some(Duration::from_secs(30)));
        assert_eq!(parse_every("2m"), Some(Duration::from_secs(120)));
        assert_eq!(parse_every("1h"), Some(Duration::from_secs(3600)));
        let never: Conf = toml::from_str("[remotes]\nfetch_every = \"0s\"\n").expect("it parses");
        assert_eq!(never.fetch_every().unwrap(), None);
        assert_eq!(parse_every("0"), Some(Duration::ZERO));
        // no unit, an unknown one, a fraction or a sign is refused, naming the key
        for bad in ["5", "5d", "1.5m", "-1s", "m", ""] {
            assert_eq!(parse_every(bad), None, "`{bad}` was read");
        }
        let bad: Conf = toml::from_str("[remotes]\nfetch_every = \"5\"\n").expect("it parses");
        let error = bad
            .fetch_every()
            .expect_err("an interval with no unit was read");
        assert!(error.to_string().contains("remotes.fetch_every"), "{error}");
    }

    /// A configured clones directory is used as it is, and must be absolute
    #[test]
    fn clones_dir_must_be_absolute() {
        // an absolute directory wins over the default
        let conf: Conf =
            toml::from_str("[remotes]\nclones = \"/srv/reef/clones\"\n").expect("it parses");
        assert_eq!(
            conf.clones_dir().unwrap(),
            std::path::Path::new("/srv/reef/clones")
        );
        // a relative one would move with the service's working directory, so it is refused
        let conf: Conf = toml::from_str("[remotes]\nclones = \"clones\"\n").expect("it parses");
        let error = conf
            .clones_dir()
            .expect_err("a relative directory was used");
        assert!(error.to_string().contains("remotes.clones"), "{error}");
    }

    /// Search by meaning is on with no model directory unless the config says otherwise, and a
    /// model directory must be absolute
    #[test]
    fn search_is_by_meaning_unless_turned_off() {
        // on, fetched from Hugging Face, by default
        let conf: Conf = toml::from_str("").expect("an empty config parses");
        assert!(conf.search.semantic && conf.search.model.is_none());
        // off, or from a directory named from the root
        let conf: Conf = toml::from_str("[search]\nsemantic = false\nmodel = \"/srv/bge\"\n")
            .expect("it parses");
        assert!(!conf.search.semantic);
        conf.check_search().unwrap();
        // a relative one would move with the service's working directory, so it is refused
        let conf: Conf = toml::from_str("[search]\nmodel = \"bge\"\n").expect("it parses");
        let error = conf
            .check_search()
            .expect_err("a relative directory was kept");
        assert!(error.to_string().contains("search.model"), "{error}");
    }

    /// A configured token key is used as it is, must be absolute, and defaults beside shoal's
    /// data but outside it
    #[test]
    fn token_key_must_be_absolute() {
        // an absolute file wins over the default
        let conf: Conf =
            toml::from_str("[remotes]\ntoken_key = \"/etc/reef/token.key\"\n").expect("it parses");
        assert_eq!(
            conf.token_key_path().unwrap(),
            std::path::Path::new("/etc/reef/token.key")
        );
        // a relative one would move with the service's working directory, so it is refused
        let conf: Conf =
            toml::from_str("[remotes]\ntoken_key = \"token.key\"\n").expect("it parses");
        let error = conf.token_key_path().expect_err("a relative file was used");
        assert!(error.to_string().contains("remotes.token_key"), "{error}");
        // the default sits beside shoal's data directory, never in it
        let conf = Conf::default();
        let (Ok(data), Ok(key)) = (conf.data_dir(), conf.token_key_path()) else {
            return;
        };
        assert_eq!(key.parent(), data.parent());
        assert!(!key.starts_with(&data), "{}", key.display());
        assert!(key.ends_with("reef/token.key"), "{}", key.display());
    }

    /// With nothing configured, clones sit beside shoal's data, under reef's data directory
    #[test]
    fn clones_default_beside_shoals_data() {
        // both defaults, whichever variable this test runs with
        let conf = Conf::default();
        let (Ok(data), Ok(clones)) = (conf.data_dir(), conf.clones_dir()) else {
            return;
        };
        assert_eq!(data.parent(), clones.parent());
        assert!(clones.ends_with("reef/clones"), "{}", clones.display());
    }
}
