//! Remote projects' personal access tokens, sealed under a key the service keeps apart from its
//! store (C159)
//!
//! - **The key is a file of its own.** 32 random bytes, as hex, in a file only the service's
//!   account reads, made the first time the service opens. It sits beside the store's data, never
//!   in it, so a backup of the store, an external shoal node or a cluster's disks never hold it.
//! - **A key has an id**, the first 8 hex digits of its SHA-256, which each sealed token keeps, so
//!   a token sealed under a key this service doesn't have says so rather than failing as a bad
//!   token.
//! - **A token is sealed with ChaCha20-Poly1305**, from the ring rustls uses, under a random
//!   96-bit nonce. Its project and its remote's URL are its associated data, so a sealed token
//!   copied into another remote's row opens for no other.
//! - **The sealed form is hex** of the nonce, the ciphertext and the tag, so a remote's row keeps
//!   it as a string in its JSON.

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use tracing::instrument;

/// How many bytes a key is
const KEY_LEN: usize = 32;

/// How many bytes a tag is, after the ciphertext
const TAG_LEN: usize = 16;

/// The key remote projects' tokens are sealed under
pub struct TokenKey {
    /// The key, ready to seal and open with
    key: LessSafeKey,
    /// The first 8 hex digits of the key's SHA-256, which each token sealed under it keeps
    id: String,
}

impl std::fmt::Debug for TokenKey {
    /// Shows the key's id alone, never the key
    ///
    /// # Arguments
    ///
    /// * `f` - The formatter to write to
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenKey").field("id", &self.id).finish()
    }
}

/// A sealed token that doesn't open: its key's id matches but its bytes, or what it was sealed
/// for, don't
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unopened;

impl std::fmt::Display for Unopened {
    /// Says the token doesn't open
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the sealed token doesn't open under this key")
    }
}

impl std::error::Error for Unopened {}

impl TokenKey {
    /// A key from its bytes
    ///
    /// # Arguments
    ///
    /// * `bytes` - The key's 32 bytes
    pub fn from_bytes(bytes: &[u8; KEY_LEN]) -> TokenKey {
        // its id is a short digest of it, which says nothing of the key
        let digest = Sha256::digest(bytes);
        let id = hex(&digest[..4]);
        let unbound = UnboundKey::new(&CHACHA20_POLY1305, bytes)
            .expect("a ChaCha20-Poly1305 key is 32 bytes, as this one is");
        TokenKey {
            key: LessSafeKey::new(unbound),
            id,
        }
    }

    /// A new key of random bytes
    pub fn random() -> anyhow::Result<TokenKey> {
        // the operating system's randomness, as a push secret is made from
        let bytes = random_key()?;
        Ok(TokenKey::from_bytes(&bytes))
    }

    /// Reads the key a file holds, or makes one there if there is no file
    ///
    /// A new key's file is made readable by the service's account alone, in a directory made
    /// for it alone if there is none. A file that is there but doesn't hold a key is refused,
    /// rather than written over, since every token sealed under it would be lost.
    ///
    /// # Arguments
    ///
    /// * `path` - The key's file, absolute
    #[instrument(name = "TokenKey::load_or_make", skip_all, err(Debug))]
    pub fn load_or_make(path: &Path) -> anyhow::Result<TokenKey> {
        // a key there already is the one every token was sealed under
        match std::fs::read_to_string(path) {
            Ok(text) => return read_key(path, &text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => anyhow::bail!("reading the token key {}: {error}", path.display()),
        }
        // else a new one, in a directory only this account reads if it has to be made
        if let Some(parent) = path.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|error| {
                    anyhow::anyhow!("making {} for the token key: {error}", parent.display())
                })?;
        }
        let bytes = random_key()?;
        // made here alone, so a service opening beside this one keeps the key it made instead
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path);
        let mut file = match made {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let text = std::fs::read_to_string(path).map_err(|error| {
                    anyhow::anyhow!("reading the token key {}: {error}", path.display())
                })?;
                return read_key(path, &text);
            }
            Err(error) => anyhow::bail!("making the token key {}: {error}", path.display()),
        };
        // written whole and on disk before any token is sealed under it
        file.write_all(format!("{}\n", hex(&bytes)).as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|error| {
                anyhow::anyhow!("writing the token key {}: {error}", path.display())
            })?;
        tracing::info!(path = %path.display(), "made a new key to seal remote projects' tokens");
        Ok(TokenKey::from_bytes(&bytes))
    }

    /// The key's id: the first 8 hex digits of its SHA-256
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Seals a token for what it is used for, as hex of the nonce, the ciphertext and the tag
    ///
    /// # Arguments
    ///
    /// * `token` - The token
    /// * `aad` - What it is sealed for, which opening it must name again: see [`aad`]
    ///
    /// # Examples
    ///
    /// ```
    /// use reef_service::seal::{TokenKey, aad};
    ///
    /// let key = TokenKey::random().unwrap();
    /// let sealed = key.seal("glpat-secret", &aad("shop", "https://example.com/shop.git")).unwrap();
    /// assert!(!sealed.contains("glpat"));
    /// assert_eq!(
    ///     key.open(&sealed, &aad("shop", "https://example.com/shop.git")).unwrap(),
    ///     "glpat-secret"
    /// );
    /// ```
    #[instrument(name = "TokenKey::seal", skip_all, err(Debug))]
    pub fn seal(&self, token: &str, aad: &str) -> anyhow::Result<String> {
        // a random nonce, so no two seals under this key share one
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce)
            .map_err(|error| anyhow::anyhow!("no randomness to seal a token with: {error}"))?;
        // the token sealed in place, its tag after it
        let mut sealed = token.as_bytes().to_vec();
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(aad.as_bytes()),
                &mut sealed,
            )
            .map_err(|_| anyhow::anyhow!("a token couldn't be sealed"))?;
        // the nonce first, so opening finds it
        let mut stored = nonce.to_vec();
        stored.extend_from_slice(&sealed);
        Ok(hex(&stored))
    }

    /// Opens a token this key sealed for the same use
    ///
    /// # Arguments
    ///
    /// * `sealed` - The token as [`TokenKey::seal`] sealed it
    /// * `aad` - What it was sealed for
    #[instrument(name = "TokenKey::open", skip_all, err(Debug))]
    pub fn open(&self, sealed: &str, aad: &str) -> Result<String, Unopened> {
        // its nonce, then its ciphertext and tag
        let bytes = unhex(sealed).ok_or(Unopened)?;
        if bytes.len() < NONCE_LEN + TAG_LEN {
            return Err(Unopened);
        }
        let (nonce, sealed) = bytes.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Unopened)?;
        // opened in place, refused if a byte of it or what it was sealed for changed
        let mut sealed = sealed.to_vec();
        let opened = self
            .key
            .open_in_place(nonce, Aad::from(aad.as_bytes()), &mut sealed)
            .map_err(|_| Unopened)?;
        String::from_utf8(opened.to_vec()).map_err(|_| Unopened)
    }
}

/// What a remote project's token is sealed for: its project and its remote's URL
///
/// # Arguments
///
/// * `project` - The project's name
/// * `url` - Its remote's URL
pub fn aad(project: &str, url: &str) -> String {
    // a name holds no newline, so the two can't run together as another pair
    format!("{project}\n{url}")
}

/// A key read from its file's text, refused if it isn't 64 hex digits
///
/// # Arguments
///
/// * `path` - The file, for the message if it holds no key
/// * `text` - What it holds
fn read_key(path: &Path, text: &str) -> anyhow::Result<TokenKey> {
    // 32 bytes as hex, and nothing else but a trailing newline
    let bytes = unhex(text.trim())
        .and_then(|bytes| <[u8; KEY_LEN]>::try_from(bytes).ok())
        .ok_or_else(|| {
            anyhow::anyhow!(
                "the token key {} doesn't hold {} hex digits: restore it from a backup, or move \
                 it away for a new key and set every remote project's token again",
                path.display(),
                KEY_LEN * 2
            )
        })?;
    Ok(TokenKey::from_bytes(&bytes))
}

/// A new key's 32 random bytes
fn random_key() -> anyhow::Result<[u8; KEY_LEN]> {
    // the operating system's randomness
    let mut bytes = [0u8; KEY_LEN];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("no randomness for a token key: {error}"))?;
    Ok(bytes)
}

/// Bytes as lowercase hex
///
/// # Arguments
///
/// * `bytes` - The bytes
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Bytes from hex, in either case, or `None` if it isn't hex
///
/// # Arguments
///
/// * `hex` - The hex, two digits a byte
fn unhex(hex: &str) -> Option<Vec<u8>> {
    // an even number of digits, each pair a byte
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    hex.as_bytes()
        .chunks(2)
        .map(|pair| {
            let high = (pair[0] as char).to_digit(16)?;
            let low = (pair[1] as char).to_digit(16)?;
            Some((high * 16 + low) as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{TokenKey, aad};
    use std::os::unix::fs::PermissionsExt;

    /// A directory of this test's own, empty
    ///
    /// # Arguments
    ///
    /// * `name` - The test's name
    fn scratch(name: &str) -> std::path::PathBuf {
        // under the temp dir, by this process and this test, so parallel tests never meet
        let root = std::env::temp_dir().join(format!("reef-seal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    /// A token sealed for a project's remote opens for it alone, and says nothing of itself
    #[test]
    fn a_sealed_token_opens_for_its_own_remote_alone() -> anyhow::Result<()> {
        // a token sealed for one remote
        let key = TokenKey::random()?;
        let shop = aad("shop", "https://example.com/shop.git");
        let sealed = key.seal("glpat-hunter2", &shop)?;
        assert!(!sealed.contains("hunter2"), "{sealed}");
        assert!(sealed.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(key.open(&sealed, &shop)?, "glpat-hunter2");
        // sealed twice, it reads differently, under a nonce of its own
        assert_ne!(key.seal("glpat-hunter2", &shop)?, sealed);
        // another project or another URL opens nothing
        assert!(
            key.open(&sealed, &aad("bank", "https://example.com/shop.git"))
                .is_err()
        );
        assert!(
            key.open(&sealed, &aad("shop", "https://example.com/bank.git"))
                .is_err()
        );
        // nor does another key, a changed byte, or something that isn't sealed at all
        let other = TokenKey::random()?;
        assert_ne!(other.id(), key.id());
        assert!(other.open(&sealed, &shop).is_err());
        let mut flipped = sealed.clone().into_bytes();
        let last = flipped.len() - 1;
        flipped[last] = if flipped[last] == b'0' { b'1' } else { b'0' };
        assert!(key.open(&String::from_utf8(flipped)?, &shop).is_err());
        for junk in ["", "zz", "00", &sealed[..20]] {
            assert!(key.open(junk, &shop).is_err(), "{junk} opened");
        }
        // and a key's Debug shows its id alone
        let shown = format!("{key:?}");
        assert_eq!(shown, format!("TokenKey {{ id: {:?} }}", key.id()));
        Ok(())
    }

    /// A key is made readable by its account alone, in a directory made for it alone, and read
    /// back as the same key after
    #[test]
    fn a_key_file_is_made_private_and_read_back() -> anyhow::Result<()> {
        // a key where there is no directory yet
        let root = scratch("made");
        let path = root.join("reef").join("token.key");
        let made = TokenKey::load_or_make(&path)?;
        let file = std::fs::metadata(&path)?.permissions().mode() & 0o777;
        let dir = std::fs::metadata(path.parent().unwrap())?
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file, 0o600, "the key's file is {file:o}");
        assert_eq!(dir, 0o700, "its directory is {dir:o}");
        // 64 hex digits and a newline
        let text = std::fs::read_to_string(&path)?;
        assert_eq!(text.len(), 65, "{text:?}");
        // read back as the same key, which opens what the first sealed
        let read = TokenKey::load_or_make(&path)?;
        assert_eq!(read.id(), made.id());
        let sealed = made.seal("t", "a\nb")?;
        assert_eq!(read.open(&sealed, "a\nb")?, "t");
        assert_eq!(std::fs::read_to_string(&path)?, text);
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }

    /// A file there that holds no key is refused, and left as it was
    #[test]
    fn a_malformed_key_file_is_refused() -> anyhow::Result<()> {
        // a file of the wrong length, and one that isn't hex
        let root = scratch("malformed");
        std::fs::create_dir_all(&root)?;
        let path = root.join("token.key");
        for bad in ["abcd\n", &format!("{}\n", "g".repeat(64)), ""] {
            std::fs::write(&path, bad)?;
            let error = TokenKey::load_or_make(&path).expect_err(bad).to_string();
            assert!(error.contains("token key"), "{error}");
            assert!(error.contains(&path.display().to_string()), "{error}");
            assert_eq!(std::fs::read_to_string(&path)?, bad);
        }
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
}
