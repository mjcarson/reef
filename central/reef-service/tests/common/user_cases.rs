//! The users' and tokens' cases, each generic over the backend so it runs against shoal and the
//! twin

use reef_api::TokenKind;
use reef_service::{UserDropped, UserKept};

use super::{Fx, Reopen};

/// Users and tokens are kept by their keys: a user once under their name, judged under the lock,
/// a token under its hash and dropped by the version read, and all of it read back once the
/// store is reopened
///
/// # Arguments
///
/// * `fx` - The store
pub async fn users_and_tokens_are_kept_by_key<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // a fresh store has no users
    assert!(fx.store.users().await?.is_empty());
    // the judge sees every user, and says the first is an admin
    let added = fx
        .store
        .add_user("ada", "$argon2id$ada", &reef_api::NOBODY, |users| {
            Ok(users.is_empty())
        })
        .await?;
    let UserKept::Added(ada) = added else {
        anyhow::bail!("ada wasn't added: {added:?}");
    };
    assert!(ada.admin);
    let added = fx
        .store
        .add_user("bob", "$argon2id$bob", &reef_api::NOBODY, |users| {
            Ok(users.is_empty())
        })
        .await?;
    assert!(
        matches!(&added, UserKept::Added(user) if !user.admin),
        "{added:?}"
    );
    // a name taken is said so, and a judge's refusal writes nothing
    let taken = fx
        .store
        .add_user("bob", "$argon2id$x", &reef_api::NOBODY, |_| Ok(false))
        .await?;
    assert_eq!(taken, UserKept::NameTaken);
    let refused = fx
        .store
        .add_user("carol", "$argon2id$c", &reef_api::NOBODY, |_| {
            anyhow::bail!("not allowed")
        })
        .await;
    assert!(refused.is_err());
    // each read by name, with its password's hash
    let stored = fx.store.user("bob").await?.expect("bob reads back");
    assert_eq!(stored.password, "$argon2id$bob");
    assert_eq!(fx.store.user("carol").await?, None);
    // a token kept by its hash, and read back by it alone
    let hash = "a".repeat(64);
    let kept = fx
        .store
        .keep_token(&hash, "ada", TokenKind::Browser, "a browser", Some(9))
        .await?;
    assert_eq!(fx.store.token(&hash).await?, Some(kept.clone()));
    assert_eq!(fx.store.token(&"b".repeat(64)).await?, None);
    assert!(kept.expired(9) && !kept.expired(8));
    // all of it read back once the store is reopened
    let fx = fx.reopen().await?;
    let names: Vec<_> = fx
        .store
        .users()
        .await?
        .into_iter()
        .map(|stored| (stored.user.name, stored.user.admin))
        .collect();
    assert_eq!(
        names,
        [("ada".to_string(), true), ("bob".to_string(), false)]
    );
    let read = fx.store.token(&hash).await?.expect("the token reads back");
    assert_eq!(read, kept);
    // dropped over the version read, once
    assert!(fx.store.drop_token(&read).await?);
    assert!(!fx.store.drop_token(&read).await?);
    assert_eq!(fx.store.token(&hash).await?, None);
    Ok(())
}

/// A user is removed under the lock with every token of theirs, never the last admin, and a
/// password is rewritten only over the version read
///
/// # Arguments
///
/// * `fx` - The store
pub async fn users_are_removed_with_their_tokens<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    // an admin and a user, with two tokens of bob's and one of ada's
    fx.store
        .add_user("ada", "$argon2id$ada", &reef_api::NOBODY, |_| Ok(true))
        .await?;
    fx.store
        .add_user("bob", "$argon2id$bob", &reef_api::NOBODY, |_| Ok(false))
        .await?;
    for (hash, user) in [("c", "bob"), ("a", "bob"), ("b", "ada")] {
        let hash = hash.repeat(64);
        fx.store
            .keep_token(&hash, user, TokenKind::Cli, "a case", None)
            .await?;
    }
    // every token in hash order, or one user's
    let hashes = |tokens: Vec<reef_service::StoredToken>| -> Vec<String> {
        tokens
            .into_iter()
            .map(|token| token.hash[..1].to_string())
            .collect()
    };
    assert_eq!(hashes(fx.store.tokens(None).await?), ["a", "b", "c"]);
    assert_eq!(hashes(fx.store.tokens(Some("bob")).await?), ["a", "c"]);
    assert!(fx.store.tokens(Some("carol")).await?.is_empty());
    // a password rewritten over the version read, and a stale read written nowhere
    let bob = fx.store.user("bob").await?.expect("bob reads back");
    assert!(fx.store.rewrite_user(&bob, "$argon2id$new", false).await?);
    assert!(!fx.store.rewrite_user(&bob, "$argon2id$stale", true).await?);
    let rewritten = fx.store.user("bob").await?.expect("bob reads back");
    assert_eq!(rewritten.password, "$argon2id$new");
    assert_eq!(rewritten.user, bob.user);
    // the judge is heard first, even for a user nobody has
    let refused = fx
        .store
        .remove_user("nobody", |_| anyhow::bail!("not allowed"))
        .await;
    assert!(refused.is_err());
    let missing = fx.store.remove_user("nobody", |_| Ok(())).await?;
    assert_eq!(missing, UserDropped::NoSuchUser);
    // the last admin stays, and their tokens with them
    let last = fx.store.remove_user("ada", |_| Ok(())).await?;
    assert_eq!(last, UserDropped::LastAdmin);
    assert!(fx.store.user("ada").await?.is_some());
    // bob goes, his tokens with him, and ada's stay
    let removed = fx.store.remove_user("bob", |_| Ok(())).await?;
    assert_eq!(removed, UserDropped::Removed { revoked: 2 });
    assert_eq!(fx.store.user("bob").await?, None);
    assert_eq!(hashes(fx.store.tokens(None).await?), ["b"]);
    // and so it reads once the store is reopened
    let fx = fx.reopen().await?;
    let names: Vec<_> = fx
        .store
        .users()
        .await?
        .into_iter()
        .map(|stored| stored.user.name)
        .collect();
    assert_eq!(names, ["ada"]);
    assert_eq!(hashes(fx.store.tokens(None).await?), ["b"]);
    // a second admin lets the first go
    fx.store
        .add_user("dan", "$argon2id$dan", &reef_api::NOBODY, |_| Ok(true))
        .await?;
    let removed = fx.store.remove_user("ada", |_| Ok(())).await?;
    assert_eq!(removed, UserDropped::Removed { revoked: 1 });
    Ok(())
}

/// The author of a write by a user, as their token signs them in
///
/// # Arguments
///
/// * `name` - The user's name
pub fn author_of(name: &str) -> reef_api::Author {
    reef_api::Author {
        user: Some(name.to_string()),
        ..reef_api::Author::default()
    }
}

/// A preference to set, or to clear where no value is given
///
/// # Arguments
///
/// * `value` - The value of `mode`, or `None` to clear it
/// * `scope` - Where it is set
pub fn mode_set(value: Option<&str>, scope: reef_api::Scope) -> reef_api::SetPreference {
    reef_api::SetPreference {
        key: reef_api::preference::MODE.to_string(),
        value: value.map(str::to_string),
        scope,
    }
}

/// A user's preferences are kept in their own row: a key never set reads as its default, each one
/// set reads back once the store is reopened with who set it, a password rewritten keeps them, a
/// name no user has keeps none, and a removed user's go with them
///
/// # Arguments
///
/// * `fx` - The store
pub async fn preferences_are_kept_with_their_user<B: Reopen>(fx: Fx<B>) -> anyhow::Result<()> {
    use reef_api::{Scope, WorkMode};
    // an admin and a user, neither of whom set anything, so every key reads as its default
    fx.store
        .add_user("ada", "$argon2id$ada", &reef_api::NOBODY, |_| Ok(true))
        .await?;
    fx.store
        .add_user("bob", "$argon2id$bob", &reef_api::NOBODY, |_| Ok(false))
        .await?;
    let central = fx.plan.clone();
    let unset = fx.store.preferences("bob").await?;
    assert!(unset.set.is_empty());
    assert_eq!(unset.value("mode", &Scope::Own).value, "plan");
    assert_eq!(unset.mode(&central), WorkMode::Plan);
    // bob prefers auto mode for everything, and plan mode again for the case's plan
    let own = mode_set(Some("auto"), Scope::Own);
    let (set, changed) = fx
        .store
        .set_preference("bob", &own, &author_of("bob"))
        .await?
        .expect("bob is a user");
    assert!(changed);
    assert_eq!(set.mode(&central), WorkMode::Auto);
    let planned = mode_set(Some("plan"), Scope::plan(&central));
    fx.store
        .set_preference("bob", &planned, &author_of("bob"))
        .await?;
    // setting what it holds already changes nothing
    let (_, changed) = fx
        .store
        .set_preference("bob", &own, &author_of("bob"))
        .await?
        .expect("bob is a user");
    assert!(!changed);
    // a password rewritten keeps them, and ada's stay her own
    let stored = fx.store.user("bob").await?.expect("bob reads back");
    assert!(
        fx.store
            .rewrite_user(&stored, "$argon2id$new", false)
            .await?
    );
    assert!(fx.store.preferences("ada").await?.set.is_empty());
    // all of it read back once the store is reopened, with who set each and when
    let fx = fx.reopen().await?;
    let read = fx.store.preferences("bob").await?;
    assert_eq!(read.set.len(), 2);
    assert_eq!(read.set[0].scope, Scope::Own);
    assert_eq!(read.set[0].set_by, author_of("bob"));
    assert!(read.set[0].set_at > 0);
    assert_eq!(read.mode(&central), WorkMode::Plan);
    let docs = reef_model::PlanName::new("reef", "docs")?;
    assert_eq!(read.mode(&docs), WorkMode::Auto);
    // a name no user has keeps none, and is set for nobody
    assert!(fx.store.preferences("carol").await?.set.is_empty());
    assert!(
        fx.store
            .set_preference("carol", &own, &author_of("carol"))
            .await?
            .is_none()
    );
    // and a removed user's go with them, so a new user of the name starts at the defaults
    fx.store.remove_user("bob", |_| Ok(())).await?;
    assert!(fx.store.preferences("bob").await?.set.is_empty());
    fx.store
        .add_user("bob", "$argon2id$bob2", &reef_api::NOBODY, |_| Ok(false))
        .await?;
    assert_eq!(
        fx.store.preferences("bob").await?.mode(&docs),
        WorkMode::Plan
    );
    Ok(())
}
