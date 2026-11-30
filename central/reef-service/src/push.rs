//! A forge's push webhook: how a delivery says it was sent with a project's push secret (C78)
//!
//! A remote project keeps a secret of its own, which its forge sends a webhook with. A delivery
//! is judged by it before anything else is looked at, so a caller who isn't signed in learns
//! nothing from one that isn't signed:
//!
//! - **Most forges sign the body.** GitHub sends `X-Hub-Signature-256: sha256=<hex>`, as Gitea,
//!   Forgejo and Bitbucket do, and Bitbucket `X-Hub-Signature` too; Gitea, Forgejo and Gogs also
//!   send a bare hex signature under their own names. Each is an HMAC-SHA256 of the raw body,
//!   checked in constant time by ring.
//! - **GitLab sends the secret itself,** as `X-Gitlab-Token`. It is compared by its SHA-256, so
//!   how long the comparison takes says nothing of the secret.
//! - **A signature wins over a token.** A delivery that sends both is judged by its signature.

use axum::http::HeaderMap;
use ring::hmac;
use sha2::{Digest, Sha256};

/// The headers a forge sends an HMAC-SHA256 of its body under, `sha256=` first where it says so
const SIGNED: [(&str, Option<&str>); 5] = [
    ("x-hub-signature-256", Some("sha256=")),
    ("x-hub-signature", Some("sha256=")),
    ("x-gitea-signature", None),
    ("x-forgejo-signature", None),
    ("x-gogs-signature", None),
];

/// The header GitLab sends a webhook's secret in
const GITLAB_TOKEN: &str = "x-gitlab-token";

/// How a delivery says it was sent with a project's push secret
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    /// An HMAC-SHA256 of its body, keyed by the secret
    Hmac(Vec<u8>),
    /// The secret itself, as GitLab sends it
    Token(String),
}

/// How a delivery's headers say it was signed, or `None` if they say nothing a forge sends
///
/// A header a forge sends that doesn't read as hex is a signature no secret makes, so a
/// delivery that sends one is refused rather than judged by a token it sent beside it.
///
/// # Arguments
///
/// * `headers` - The delivery's headers
///
/// # Examples
///
/// ```
/// use axum::http::{HeaderMap, HeaderValue};
/// use reef_service::push::{Signature, signature};
///
/// let mut headers = HeaderMap::new();
/// headers.insert("x-gitlab-token", HeaderValue::from_static("secret"));
/// assert_eq!(signature(&headers), Some(Signature::Token("secret".to_string())));
/// ```
pub fn signature(headers: &HeaderMap) -> Option<Signature> {
    // a signature of the body, under the first header a forge sends one in
    for (name, prefix) in SIGNED {
        let Some(value) = headers.get(name) else {
            continue;
        };
        // its hex, after the algorithm it names where the forge names one
        let text = value.to_str().unwrap_or_default().trim();
        let hex = match prefix {
            Some(prefix) => text.strip_prefix(prefix).unwrap_or_default(),
            None => text,
        };
        return Some(Signature::Hmac(unhex(hex).unwrap_or_default()));
    }
    // else the secret itself, as GitLab sends it
    headers
        .get(GITLAB_TOKEN)
        .and_then(|value| value.to_str().ok())
        .map(|token| Signature::Token(token.trim().to_string()))
}

/// Whether a delivery was sent with a secret: its signature that of its body, or its token the
/// secret, each compared in constant time
///
/// # Arguments
///
/// * `secret` - The project's push secret
/// * `body` - The delivery's body, as it was sent
/// * `signature` - How the delivery says it was signed
///
/// # Examples
///
/// ```
/// use reef_service::push::{Signature, verify};
///
/// let token = Signature::Token("secret".to_string());
/// assert!(verify("secret", b"{}", &token));
/// assert!(!verify("another", b"{}", &token));
/// ```
pub fn verify(secret: &str, body: &[u8], signature: &Signature) -> bool {
    match signature {
        // the body's HMAC under the secret, which ring compares in constant time
        Signature::Hmac(tag) => {
            let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
            hmac::verify(&key, body, tag).is_ok()
        }
        // the secret itself, compared by its digest, so the time taken says nothing of it
        Signature::Token(token) => {
            Sha256::digest(token.as_bytes()) == Sha256::digest(secret.as_bytes())
        }
    }
}

/// Makes a new push secret: 32 random bytes as lowercase hex
pub fn new_secret() -> anyhow::Result<String> {
    // the operating system's randomness, as a user's token is made from
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("no randomness for a push secret: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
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
    use super::{Signature, new_secret, signature, unhex, verify};
    use axum::http::{HeaderMap, HeaderValue};

    /// The secret GitHub's docs sign their example with
    const SECRET: &str = "It's a Secret to Everybody";

    /// The body GitHub's docs sign
    const BODY: &[u8] = b"Hello, World!";

    /// The signature GitHub's docs give for that body under that secret
    const SIGNED: &str = "757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";

    /// Headers holding one header's value
    ///
    /// # Arguments
    ///
    /// * `name` - The header's name
    /// * `value` - Its value
    fn one(name: &'static str, value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_str(value).unwrap());
        headers
    }

    /// A delivery is judged by its forge's signature or token, in constant time: GitHub's own
    /// example passes under each header a forge sends it in, and a wrong one, a wrong token or
    /// a malformed one is refused
    #[test]
    fn deliveries_are_judged_by_their_forges_signature_or_token() {
        // GitHub's example, under each header a forge signs a body in
        for headers in [
            one("x-hub-signature-256", &format!("sha256={SIGNED}")),
            one("x-hub-signature", &format!("sha256={SIGNED}")),
            one("x-gitea-signature", SIGNED),
            one("x-forgejo-signature", &SIGNED.to_uppercase()),
            one("x-gogs-signature", &format!(" {SIGNED} ")),
        ] {
            let signed = signature(&headers).expect("a forge's signature is read");
            assert!(verify(SECRET, BODY, &signed), "{headers:?} was refused");
            // and the same signature over another body, or under another secret, isn't
            assert!(!verify(SECRET, b"Hello, World?", &signed));
            assert!(!verify("another secret", BODY, &signed));
        }
        // a signature with no `sha256=` where GitHub sends one, or one that isn't hex, signs nothing
        for headers in [
            one("x-hub-signature-256", SIGNED),
            one("x-hub-signature", &format!("sha1={SIGNED}")),
            one("x-gitea-signature", &SIGNED[1..]),
            one("x-gitea-signature", &SIGNED.replace('7', "g")),
            one("x-hub-signature-256", "sha256="),
        ] {
            let signed = signature(&headers).expect("a forge's header is read");
            assert!(
                !verify(SECRET, BODY, &signed),
                "{headers:?} was let through"
            );
        }
        // GitLab's token is the secret itself, and a signature beside it wins
        let token = signature(&one("x-gitlab-token", SECRET)).unwrap();
        assert_eq!(token, Signature::Token(SECRET.to_string()));
        assert!(verify(SECRET, BODY, &token));
        assert!(!verify(
            SECRET,
            BODY,
            &Signature::Token("It's a secret".to_string())
        ));
        let mut both = one("x-gitea-signature", "00");
        both.insert("x-gitlab-token", HeaderValue::from_static(SECRET));
        assert!(!verify(SECRET, BODY, &signature(&both).unwrap()));
        // and a delivery that says nothing a forge sends isn't signed at all
        assert_eq!(signature(&HeaderMap::new()), None);
        assert_eq!(signature(&one("authorization", "Bearer x")), None);
    }

    /// A new secret is 64 hex digits, and no two are alike
    #[test]
    fn secrets_are_random_hex() {
        // two secrets, each 32 bytes as hex
        let (one, two) = (new_secret().unwrap(), new_secret().unwrap());
        assert_eq!(one.len(), 64);
        assert_eq!(unhex(&one).map(|bytes| bytes.len()), Some(32));
        assert_ne!(one, two);
        // and hex reads back in either case, but nothing else does
        assert_eq!(unhex("0aFf"), Some(vec![0x0a, 0xff]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
