//! The sign-in suite's cases, each generic over the backend so it runs against shoal and the twin
//!
//! Each case serves its fixture's service on a loopback port of its own, which asks every caller
//! to sign in, as every central reef does, and calls it as the CLI and a browser do: with a
//! token as `Authorization: Bearer`, with the sign-in cookie, or with nothing.

use reef_api::user::SIGN_IN_COOKIE;
use reef_api::{
    AddedProject, ApiError, Author, Build, Checked, ErrorCode, IssuedToken, Listing, Me,
    NewProject, NewUser, PasswordChange, PasswordChanged, Project, PushSecret, SignIn, SignedOut,
    TokenInfo, TokenKind, User, UserAdded, UserRemoved, Writer, paths,
};
use reef_model::{Description, NodeSpec, PlanName};
use reef_service::service::token_hash;
use reef_service::{Asker, Backend, KeptRemote, Recovered, Served, Unkeepable};
use reqwest::header::{
    ACCEPT, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_SECURITY_POLICY, CONTENT_TYPE, COOKIE,
    LOCATION, RETRY_AFTER, SET_COOKIE, WWW_AUTHENTICATE,
};
use reqwest::{Method, StatusCode, Version};
use std::time::Duration;

use super::Fx;
use super::git;
use super::http::{Ax, Client, TESTER, fake_client, stamped};
use reef_api::{NodePut, NodeWrite, Puts};

/// The password every case's users sign in with
pub const PASSWORD: &str = "correct horse battery";

/// A node that says why and what, for a put to write
///
/// # Arguments
///
/// * `id` - The node's id
fn work(id: &str) -> Puts {
    let node = NodeWrite {
        spec: NodeSpec {
            id: id.to_string(),
            title: Some(format!("{id} Some work")),
            description: Some(Description {
                why: Some(format!("Without {id}, something is missing.")),
                what: Some(format!("With {id}, it is there.")),
                details: None,
            }),
            ..NodeSpec::default()
        },
        body: format!("# {id}\n"),
        order: 0,
    };
    Puts::new(vec![NodePut::new(node, None)])
}

/// A new user's request, with the cases' password
///
/// # Arguments
///
/// * `name` - Their name
/// * `admin` - Whether they are to be an admin
pub fn new_user(name: &str, admin: bool) -> NewUser {
    NewUser {
        name: name.to_string(),
        password: PASSWORD.to_string(),
        admin,
    }
}

/// Adds the first user, an admin, straight to the service, as from its own host
///
/// # Arguments
///
/// * `ax` - The served service
/// * `name` - The admin's name
pub async fn first_admin<B: Backend + 'static>(ax: &Ax<B>, name: &str) -> anyhow::Result<User> {
    // the first user, from the service's own host
    let asker = Asker {
        user: None,
        local: true,
        ..Default::default()
    };
    match ax.service.add_user(new_user(name, false), asker).await? {
        UserAdded::Added(user) => Ok(user),
        UserAdded::NameTaken => anyhow::bail!("`{name}` was taken in a fresh service"),
    }
}

/// Signs a user in through the JSON API, returning a client that sends their token
///
/// # Arguments
///
/// * `ax` - The served service
/// * `name` - The user's name
pub async fn signed_in<B: Backend + 'static>(ax: &Ax<B>, name: &str) -> anyhow::Result<Client> {
    let request = SignIn {
        name: name.to_string(),
        password: PASSWORD.to_string(),
        label: Some("a case".to_string()),
    };
    let (status, issued): (_, IssuedToken) = ax.client.post(paths::TOKENS, &request).await?;
    anyhow::ensure!(
        status == StatusCode::CREATED,
        "signing `{name}` in answered {status}"
    );
    Ok(ax.client.signed(&issued.token))
}

/// Checks an answer is a 401 that says to sign in, and with what
///
/// # Arguments
///
/// * `response` - The answer
/// * `what` - What was asked, for the message
async fn is_refused(response: reqwest::Response, what: &str) -> anyhow::Result<()> {
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{what}");
    let says = response
        .headers()
        .get(WWW_AUTHENTICATE)
        .map(|value| value.to_str().unwrap_or_default().to_string());
    assert_eq!(says.as_deref(), Some("Bearer realm=\"reef\""), "{what}");
    let error: ApiError = response.json().await?;
    assert_eq!(error.code, ErrorCode::Unauthorized, "{what}");
    Ok(())
}

/// The sign-in cookie a browser was sent, its value and its attributes
///
/// # Arguments
///
/// * `response` - The answer that set it
fn set_cookie(response: &reqwest::Response) -> Option<String> {
    response
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find(|value| value.starts_with(&format!("{SIGN_IN_COOKIE}=")))
        .map(str::to_string)
}

/// Every route of the JSON API that writes, but the ones that sign a user in or out
///
/// # Arguments
///
/// * `plan` - The plan whose routes they are
fn writes(plan: &PlanName) -> anyhow::Result<Vec<(Method, String)>> {
    let node = reef_model::NodeName::new(plan.clone(), "C1")?;
    Ok(vec![
        (Method::POST, paths::PROJECTS.to_string()),
        (Method::POST, paths::plans(&plan.project)),
        (Method::POST, paths::nodes(plan)),
        (Method::PUT, paths::revision(plan)),
        (Method::POST, paths::pages(plan)),
        (Method::POST, paths::queue(&plan.project)),
        (Method::POST, paths::fetch(&plan.project)),
        (Method::POST, paths::node_work(&node)),
        (Method::POST, paths::captures(&node)),
        (Method::POST, paths::node_comments(&node)),
        (Method::PUT, paths::node_review(&node)),
        (Method::POST, paths::node_decisions(&node)),
        (Method::POST, paths::replies(plan, 1)),
        (Method::PUT, paths::thread_state(plan, 1)),
        (Method::POST, paths::thread_resolution(plan, 1)),
        (Method::POST, paths::LOOPS.to_string()),
        (Method::POST, paths::SESSIONS.to_string()),
        (Method::POST, paths::session("s")),
        (Method::DELETE, paths::session("s")),
        (Method::POST, paths::session_orders("s")),
        (Method::POST, paths::TEST_RUNS.to_string()),
        (Method::POST, paths::test_run("r")),
        (Method::DELETE, paths::CURRENT_TOKEN.to_string()),
    ])
}

/// Unauthenticated writes are refused: every write route answers 401, a made-up token's too,
/// and the plan is as it was
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn unauthenticated_writes_are_refused<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let plan = ax.plan.clone();
    // every route that writes, each refused before its body is read
    let writes = writes(&plan)?;
    let made_up = ax.client.signed(&format!("reef_{}", "0".repeat(64)));
    for (method, path) in &writes {
        // with no token, and with one nobody was issued
        for (client, who) in [(&ax.client, "nobody"), (&made_up, "a made-up token")] {
            let request = client
                .request(method.clone(), path)
                .header("content-type", "application/json")
                .body("{}");
            is_refused(
                client.raw(request).await?,
                &format!("{method} {path} by {who}"),
            )
            .await?;
        }
    }
    // a real put the same, before its body is judged
    let (status, _): (_, ApiError) = ax.client.post(&paths::nodes(&plan), &work("C1")).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // and the plan as it was, read by a user signed in
    let ada = signed_in(&ax, "ada").await?;
    let (status, listing): (_, Listing) = ada.get(&paths::nodes(&plan)).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        listing.nodes.is_empty(),
        "a refused write was kept: {listing:?}"
    );
    // which may write it
    let (status, checked): (_, Checked) = ada.post(&paths::nodes(&plan), &work("C1")).await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    Ok(())
}

/// An unauthenticated read is refused, and a page a browser opens sends it to sign in
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn unauthenticated_reads_are_refused_and_pages_ask_for_sign_in<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    let plan = ax.plan.clone();
    // every read of a plan, its project or its stream is refused
    let reads = [
        paths::PROJECTS.to_string(),
        paths::plans(&plan.project),
        paths::plan_summaries(&plan.project),
        paths::plan(&plan),
        paths::nodes(&plan),
        paths::node(&plan, "C1"),
        paths::payload(&plan),
        paths::check(&plan),
        paths::next(&plan),
        paths::pages(&plan),
        paths::plan_comments(&plan),
        paths::work(&plan.project),
        paths::queue(&plan.project),
        paths::LOOPS.to_string(),
        paths::changes(None, None),
        format!("{}README.html", paths::docs(&plan)),
    ];
    for path in &reads {
        is_refused(ax.client.open(path).await?, &format!("GET {path}")).await?;
    }
    // a page a browser opens sends it to sign in, and back here once it has
    for (path, next) in [
        ("/".to_string(), "%2F".to_string()),
        (
            "/plans/reef/central".to_string(),
            "%2Fplans%2Freef%2Fcentral".to_string(),
        ),
        (
            format!("{}README.html", paths::docs(&plan)),
            paths::encode(&format!("{}README.html", paths::docs(&plan))),
        ),
    ] {
        let request = ax
            .client
            .request(Method::GET, &path)
            .header(ACCEPT, "text/html,*/*;q=0.8");
        let response = ax.client.raw(request).await?;
        assert_eq!(response.status(), StatusCode::SEE_OTHER, "GET {path}");
        let location = response.headers().get(LOCATION).unwrap().to_str()?;
        assert_eq!(
            location,
            format!("{}?next={next}", paths::SIGN_IN),
            "GET {path}"
        );
    }
    // the sign-in page itself answers, with no script let in
    let request = ax
        .client
        .request(Method::GET, paths::SIGN_IN)
        .header(ACCEPT, "text/html");
    let response = ax.client.raw(request).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let policy = response
        .headers()
        .get(CONTENT_SECURITY_POLICY)
        .unwrap()
        .to_str()?
        .to_string();
    assert!(policy.contains("default-src 'none'"), "{policy}");
    assert!(response.text().await?.contains("Sign in to reef"));
    // and anyone may ask who they are taken for
    let (status, me): (_, Me) = ax.client.get(paths::ME).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        me,
        Me {
            user: None,
            required: true
        }
    );
    Ok(())
}

/// The first user is added from the service's host as an admin, and only an admin adds the rest
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn the_first_user_is_an_admin_and_admins_add_the_rest<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    // with no users, anyone lists none
    let (status, users): (_, Vec<User>) = ax.client.get(paths::USERS).await?;
    assert_eq!((status, users.len()), (StatusCode::OK, 0));
    // the first, from this host, is an admin though it didn't ask to be
    let (status, added): (_, UserAdded) = ax
        .client
        .post(paths::USERS, &new_user("ada", false))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let UserAdded::Added(ada) = added else {
        anyhow::bail!("the first user wasn't added: {added:?}");
    };
    assert!(ada.admin, "the first user isn't an admin");
    // then nobody adds a user, nor lists them
    let (status, error): (_, ApiError) =
        ax.client.post(paths::USERS, &new_user("eve", true)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized)
    );
    let (status, _): (_, ApiError) = ax.client.get(paths::USERS).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // an admin adds one, no admin unless asked
    let ada_client = signed_in(&ax, "ada").await?;
    let (status, added): (_, UserAdded) = ada_client
        .post(paths::USERS, &new_user("bob", false))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(
        matches!(&added, UserAdded::Added(user) if !user.admin),
        "{added:?}"
    );
    // a user who is no admin may do neither
    let bob = signed_in(&ax, "bob").await?;
    let (status, error): (_, ApiError) = bob.post(paths::USERS, &new_user("carol", false)).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::FORBIDDEN, ErrorCode::Forbidden)
    );
    let (status, _): (_, ApiError) = bob.get(paths::USERS).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // a name taken is said so, and a name or password reef can't keep is refused
    let (status, taken): (_, UserAdded) = ada_client
        .post(paths::USERS, &new_user("bob", false))
        .await?;
    assert_eq!(
        (status, taken),
        (StatusCode::CONFLICT, UserAdded::NameTaken)
    );
    let (status, error): (_, ApiError) = ada_client
        .post(paths::USERS, &new_user("-bad", false))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    let empty = NewUser {
        password: String::new(),
        ..new_user("dan", false)
    };
    let (status, error): (_, ApiError) = ada_client.post(paths::USERS, &empty).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    // and the admin lists both, by name
    let (status, users): (_, Vec<User>) = ada_client.get(paths::USERS).await?;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<_> = users
        .iter()
        .map(|user| (user.name.as_str(), user.admin))
        .collect();
    assert_eq!(names, [("ada", true), ("bob", false)]);
    Ok(())
}

/// A token signs requests in until it is revoked, and a wrong name and a wrong password are told
/// alike
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn a_token_signs_requests_in_until_revoked<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    // the right password issues a token, shaped as one, that never expires
    let request = SignIn {
        name: "ada".to_string(),
        password: PASSWORD.to_string(),
        label: None,
    };
    let (status, issued): (_, IssuedToken) = ax.client.post(paths::TOKENS, &request).await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(reef_api::user::is_token_shaped(&issued.token), "{issued:?}");
    assert_eq!((issued.kind, issued.expires_at), (TokenKind::Cli, None));
    assert_eq!(issued.user.name, "ada");
    // a wrong password and a name nobody has are told the same
    let wrong = SignIn {
        password: "not the password".to_string(),
        ..request.clone()
    };
    let nobody = SignIn {
        name: "nobody".to_string(),
        ..request.clone()
    };
    let (status, wrong): (_, ApiError) = ax.client.post(paths::TOKENS, &wrong).await?;
    assert_eq!(
        (status, wrong.code),
        (StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized)
    );
    let (status, nobody): (_, ApiError) = ax.client.post(paths::TOKENS, &nobody).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.message, nobody.message);
    // the token names its user, and reads and writes
    let ada = ax.client.signed(&issued.token);
    let (_, me): (_, Me) = ada.get(paths::ME).await?;
    assert_eq!(me.user.map(|user| user.name).as_deref(), Some("ada"));
    let (status, _): (_, Vec<Project>) = ada.get(paths::PROJECTS).await?;
    assert_eq!(status, StatusCode::OK);
    let (status, _): (_, Checked) = ada.post(&paths::nodes(&ax.plan), &work("C1")).await?;
    assert_eq!(status, StatusCode::OK);
    // revoked, it signs nobody in, at once
    let request = ada.request(Method::DELETE, paths::CURRENT_TOKEN);
    let response = ada.raw(request).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let revoked: SignedOut = response.json().await?;
    assert!(revoked.revoked);
    is_refused(ada.open(paths::PROJECTS).await?, "a revoked token").await?;
    let (_, me): (_, Me) = ada.get(paths::ME).await?;
    assert_eq!(me.user, None);
    Ok(())
}

/// A browser signs in with a cookie it can't read, set for this origin's paths alone, and signs
/// out again
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn the_browser_signs_in_with_a_cookie<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let form = |password: &str, next: &str| {
        ax.client
            .request(Method::POST, paths::SIGN_IN)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(format!(
                "name=ada&password={}&next={}",
                paths::encode(password),
                paths::encode(next)
            ))
    };
    // a wrong password is the form again, saying so, and sets no cookie
    let response = ax
        .client
        .raw(form("wrong password", "/plans/reef/central"))
        .await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(set_cookie(&response), None);
    assert!(response.text().await?.contains("don&#39;t match"));
    // the right one sets the cookie and goes on where it was going
    let response = ax.client.raw(form(PASSWORD, "/plans/reef/central")).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers().get(LOCATION).unwrap(),
        "/plans/reef/central"
    );
    let cookie = set_cookie(&response).expect("signing in set no cookie");
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/", "Max-Age=2592000"] {
        assert!(cookie.contains(attribute), "{cookie} lacks {attribute}");
    }
    // Secure, since every port reef has speaks HTTPS
    assert!(
        cookie.contains("Secure"),
        "{cookie} isn't Secure over HTTPS"
    );
    let pair = cookie.split(';').next().unwrap().to_string();
    // but never on to another site
    let response = ax
        .client
        .raw(form(PASSWORD, "//elsewhere.example/"))
        .await?;
    assert_eq!(response.headers().get(LOCATION).unwrap(), "/");
    // with the cookie, the API and the stream answer, and the sign-in page goes straight on
    let with_cookie =
        |method: Method, path: &str| ax.client.request(method, path).header(COOKIE, &pair);
    let response = ax
        .client
        .raw(with_cookie(Method::GET, paths::PROJECTS))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let response = ax
        .client
        .raw(with_cookie(Method::GET, &paths::changes(None, None)))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    drop(response);
    let request = with_cookie(
        Method::GET,
        &format!("{}?next=%2Fplans%2Fa%2Fb", paths::SIGN_IN),
    );
    let response = ax.client.raw(request).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers().get(LOCATION).unwrap(), "/plans/a/b");
    // signing out clears the cookie, revokes its token, and goes back to sign in
    let response = ax
        .client
        .raw(with_cookie(Method::POST, paths::SIGN_OUT))
        .await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers().get(LOCATION).unwrap(), paths::SIGN_IN);
    let cleared = set_cookie(&response).expect("signing out cleared no cookie");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    // so the old cookie reads nothing, and a page it opens is sent to sign in, the cookie cleared
    let response = ax
        .client
        .raw(with_cookie(Method::GET, paths::PROJECTS))
        .await?;
    is_refused(response, "a cookie signed out").await?;
    let request = with_cookie(Method::GET, "/plans/reef/central").header(ACCEPT, "text/html");
    let response = ax.client.raw(request).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(set_cookie(&response).is_some_and(|cookie| cookie.contains("Max-Age=0")));
    Ok(())
}

/// A server whose config names no `[auth]`, as a config written for C128 or later does, asks
/// every caller to sign in, on loopback too: an anonymous read and put are refused, naming
/// `reef login`, while signing in, saying who is calling, the users' routes and the client's
/// still answer
///
/// # Arguments
///
/// * `fx` - The fixture, served as a config file with no `[auth]` says, with no user yet
pub async fn a_server_whose_config_names_no_auth_signs_every_caller_in<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    // a config naming the loopback port and the case's own certificates, and nothing of sign-in
    let file = fx.dir.join("reef.toml");
    let text = format!(
        "[api]\naddress = \"127.0.0.1:0\"\ncerts = \"{}\"\n",
        fx.dir.join("certs").display()
    );
    std::fs::write(&file, text)?;
    let served = served_client(&fx).await?;
    let ax = fx.api_reading(&file, served.clone()).await?;
    assert!(ax.address.ip().is_loopback(), "{}", ax.address);
    let plan = ax.plan.clone();
    // an anonymous read and put on loopback are refused, saying to run `reef login`
    let anonymous = [
        ax.client.request(Method::GET, paths::PROJECTS),
        ax.client
            .request(Method::POST, &paths::nodes(&plan))
            .json(&work("C1")),
    ];
    for request in anonymous {
        let response = ax.client.raw(request).await?;
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let error: ApiError = response.json().await?;
        assert_eq!(error.code, ErrorCode::Unauthorized);
        assert!(error.message.contains("reef login"), "{}", error.message);
    }
    // the sign-in page answers a browser
    let request = ax
        .client
        .request(Method::GET, paths::SIGN_IN)
        .header(ACCEPT, "text/html");
    assert_eq!(ax.client.raw(request).await?.status(), StatusCode::OK);
    // and the service says it takes the caller for nobody, and asks every caller to sign in
    let (status, me): (_, Me) = ax.client.get(paths::ME).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        me,
        Me {
            user: None,
            required: true
        }
    );
    // the users' routes say there are none, and add the first from this host
    let (status, users): (_, Vec<User>) = ax.client.get(paths::USERS).await?;
    assert_eq!((status, users.len()), (StatusCode::OK, 0));
    let (status, _): (_, UserAdded) = ax
        .client
        .post(paths::USERS, &new_user("ada", false))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    // a token for them, and with it the read goes on
    let ada = signed_in(&ax, "ada").await?;
    let (status, _): (_, Vec<Project>) = ada.get(paths::PROJECTS).await?;
    assert_eq!(status, StatusCode::OK);
    // and both client routes answer a caller with no token
    let (status, build): (_, Build) = ax.client.get(paths::CLIENT).await?;
    assert_eq!((status, build), (StatusCode::OK, served.build.clone()));
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, paths::CLIENT_BINARY))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(())
}

/// Checks every write route refuses a request a browser says came from a page of another
/// origin, signed in or not, while reads, the CLI's writes and the service's own pages' go on
///
/// # Arguments
///
/// * `ax` - The served service
/// * `client` - The client to call it as, signed in if the service asks callers to
async fn refuses_cross_origin<B: Backend + 'static>(
    ax: &Ax<B>,
    client: &Client,
) -> anyhow::Result<()> {
    let plan = ax.plan.clone();
    // every route that writes, and the ones that sign a user in or out or add one
    let mut writes = writes(&plan)?;
    writes.extend([
        (Method::POST, paths::SIGN_IN.to_string()),
        (Method::POST, paths::SIGN_OUT.to_string()),
        (Method::POST, paths::TOKENS.to_string()),
        (Method::POST, paths::USERS.to_string()),
    ]);
    // a page on another port of this host, the same site, and another site, as each browser
    // says so
    let elsewhere = [
        ("sec-fetch-site", "same-site".to_string()),
        ("sec-fetch-site", "cross-site".to_string()),
        (
            "origin",
            format!("http://127.0.0.1:{}", ax.address.port() + 1),
        ),
        ("origin", "https://evil.example".to_string()),
        ("origin", "null".to_string()),
    ];
    for (method, path) in &writes {
        for (header, value) in &elsewhere {
            let request = client
                .request(method.clone(), path)
                .header("content-type", "application/json")
                .header(*header, value)
                .body("{}");
            let response = client.raw(request).await?;
            let what = format!("{method} {path} with {header}: {value}");
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{what}");
            let error: ApiError = response.json().await?;
            assert_eq!(error.code, ErrorCode::Forbidden, "{what}");
            assert!(
                error.message.contains("its own pages"),
                "{what}: {}",
                error.message
            );
        }
    }
    // nothing they sent was kept
    let (status, listing): (_, Listing) = client.get(&paths::nodes(&plan)).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(
        listing.nodes.is_empty(),
        "a refused write was kept: {listing:?}"
    );
    // a read from another origin goes on, since no page can read what it answers
    let request = client
        .request(Method::GET, &paths::nodes(&plan))
        .header("sec-fetch-site", "cross-site")
        .header("origin", "https://evil.example");
    assert_eq!(client.raw(request).await?.status(), StatusCode::OK);
    // the CLI's write, which names no origin, goes on
    let (status, checked): (_, Checked) = client.post(&paths::nodes(&plan), &work("C1")).await?;
    assert_eq!(status, StatusCode::OK, "{checked:?}");
    // and so does a page of the service's own, as each browser says so
    let ours = [
        ("sec-fetch-site", "same-origin".to_string()),
        ("origin", format!("https://{}", ax.address)),
    ];
    for ((header, value), id) in ours.iter().zip(["C2", "C3"]) {
        let request = client
            .request(Method::POST, &paths::nodes(&plan))
            .header(*header, value)
            .json(&work(id));
        let response = client.raw(request).await?;
        assert_eq!(response.status(), StatusCode::OK, "{header}: {value}");
    }
    let (_, listing): (_, Listing) = client.get(&paths::nodes(&plan)).await?;
    assert_eq!(listing.nodes.len(), 3, "{listing:?}");
    Ok(())
}

/// Every write route of the JSON API refuses a request from a page of another origin, with
/// sign-in on, the caller's token and all, while the CLI's writes go on
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn cross_origin_writes_are_refused<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    refuses_cross_origin(&ax, &ada).await
}

/// Signing in over TLS sets a Secure cookie, and clears it Secure too, while over plain loopback
/// the cookie isn't, since a browser drops a Secure cookie set without TLS
///
/// # Arguments
///
/// * `fx` - The fixture, served over TLS beside loopback, asking callers to sign in
pub async fn signing_in_over_tls_sets_a_secure_cookie<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_over_tls().await?;
    first_admin(&ax, "ada").await?;
    let tls = &ax.tls.as_ref().expect("the fixture serves over TLS").client;
    // the sign-in form, posted as the service's own page posts it
    let form = |client: &Client| {
        client
            .request(Method::POST, paths::SIGN_IN)
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .header("origin", &client.base)
            .body(format!(
                "name=ada&password={}&next=%2F",
                paths::encode(PASSWORD)
            ))
    };
    // over TLS, the cookie is Secure, and signs the browser in there
    let response = tls.raw(form(tls)).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = set_cookie(&response).expect("signing in over TLS set no cookie");
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/", "Secure"] {
        assert!(cookie.contains(attribute), "{cookie} lacks {attribute}");
    }
    let pair = cookie.split(';').next().unwrap().to_string();
    let request = tls.request(Method::GET, paths::ME).header(COOKIE, &pair);
    let me: Me = tls.raw(request).await?.json().await?;
    assert_eq!(me.user.map(|user| user.name).as_deref(), Some("ada"));
    // signing out over TLS clears it as it was set
    let request = tls
        .request(Method::POST, paths::SIGN_OUT)
        .header(COOKIE, &pair)
        .header("origin", &tls.base);
    let response = tls.raw(request).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cleared = set_cookie(&response).expect("signing out cleared no cookie");
    assert!(
        cleared.contains("Max-Age=0") && cleared.contains("Secure"),
        "{cleared}"
    );
    // on this host's loopback port too, which speaks HTTPS as well, the cookie is Secure
    let response = ax.client.raw(form(&ax.client)).await?;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let cookie = set_cookie(&response).expect("signing in over loopback set no cookie");
    assert!(
        cookie.contains("Secure"),
        "{cookie} isn't Secure over HTTPS"
    );
    // and an origin naming plain HTTP is refused over TLS, the same host and port or not
    let request = tls
        .request(Method::POST, paths::SIGN_OUT)
        .header("origin", tls.base.replace("https://", "http://"));
    assert_eq!(tls.raw(request).await?.status(), StatusCode::FORBIDDEN);
    Ok(())
}

/// Over TLS, a client that offers HTTP/2 is answered over it, eight change streams held open
/// and a read beside them, as a browser's tabs share one connection, on this host's port as on
/// other hosts'; a client that offers only HTTP/1.1 is answered over HTTP/1.1
///
/// # Arguments
///
/// * `fx` - The fixture, served over TLS beside loopback, asking callers to sign in
pub async fn tls_serves_http2_to_a_client_that_offers_it<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_over_tls().await?;
    first_admin(&ax, "ada").await?;
    let (_, token) = try_sign_in(&ax, "ada", PASSWORD).await?;
    let token = token.expect("ada signs in");
    let over = ax.tls.as_ref().expect("the fixture serves over TLS");
    // a client that offers HTTP/2 by ALPN, as a browser does over TLS
    let tls = over.client.signed(&token);
    // eight of the project's change streams held open, as a few plan pages hold theirs
    let path = paths::changes(Some(&ax.plan.project), None);
    let mut streams = Vec::new();
    for _ in 0..8 {
        streams.push(tls.open(&path).await?);
    }
    for stream in &streams {
        assert_eq!(
            (stream.status(), stream.version()),
            (StatusCode::OK, Version::HTTP_2)
        );
    }
    // a read beside them is answered at once, over HTTP/2 too
    let read = tls.raw(tls.request(Method::GET, paths::PROJECTS)).await?;
    assert_eq!(
        (read.status(), read.version()),
        (StatusCode::OK, Version::HTTP_2)
    );
    // and a change made now reaches every stream
    let local = ax.client.signed(&token);
    let (status, _): (_, Checked) = local.post(&paths::nodes(&ax.plan), &work("C2")).await?;
    assert_eq!(status, StatusCode::OK);
    for stream in &mut streams {
        let chunk = tokio::time::timeout(Duration::from_secs(5), stream.chunk()).await??;
        let chunk = chunk.map(|bytes| String::from_utf8_lossy(&bytes).to_string());
        assert!(
            chunk.as_deref().is_some_and(|text| text.contains("C2")),
            "{chunk:?}"
        );
    }
    // a client that offers only HTTP/1.1 over TLS is answered over it
    let pem = std::fs::read(&over.minted.ca)?;
    let http1 = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(reqwest::Certificate::from_pem(&pem)?)
        .http1_only()
        .build()?;
    let request = http1
        .get(format!("{}{}", over.client.base, paths::PROJECTS))
        .bearer_auth(&token);
    let read = tokio::time::timeout(Duration::from_secs(10), request.send()).await??;
    assert_eq!(
        (read.status(), read.version()),
        (StatusCode::OK, Version::HTTP_11)
    );
    // and this host's loopback port, HTTPS as well, speaks HTTP/2 too
    let read = local
        .raw(local.request(Method::GET, paths::PROJECTS))
        .await?;
    assert_eq!(
        (read.status(), read.version()),
        (StatusCode::OK, Version::HTTP_2)
    );
    Ok(())
}

/// Sends a request's head over plain TCP to a TLS port, and reads the whole answer
///
/// # Arguments
///
/// * `address` - The port's address
/// * `head` - The request's head, up to its blank line
async fn plain_answer(address: std::net::SocketAddr, head: &str) -> anyhow::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    // the head written, then everything read until the port closes
    let mut stream = tokio::net::TcpStream::connect(address).await?;
    stream.write_all(head.as_bytes()).await?;
    let mut answer = String::new();
    tokio::time::timeout(Duration::from_secs(5), stream.read_to_string(&mut answer)).await??;
    Ok(answer)
}

/// A plain-HTTP request on a TLS port, this host's or other hosts', is answered with a 307 to
/// https at the host, port and path it asked for, its method kept, and one naming no host with
/// a 400; the port then answers over HTTPS as ever
///
/// # Arguments
///
/// * `fx` - The fixture, served over TLS beside loopback, asking callers to sign in
pub async fn plain_http_is_redirected_to_https<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_over_tls().await?;
    let wide = ax
        .tls
        .as_ref()
        .expect("the fixture serves other hosts")
        .address;
    let wide = std::net::SocketAddr::from(([127, 0, 0, 1], wide.port()));
    // a page asked for on either port, by the name it was called at, through a tunnel or not
    for address in [ax.address, wide] {
        let head = "GET /plans/reef/central?node=C1 HTTP/1.1\r\nHost: localhost:11180\r\n\
                    User-Agent: a case\r\n\r\n";
        let answer = plain_answer(address, head).await?;
        assert!(
            answer.starts_with("HTTP/1.1 307 Temporary Redirect\r\n"),
            "{address}: {answer}"
        );
        assert!(
            answer.contains("\r\nLocation: https://localhost:11180/plans/reef/central?node=C1\r\n"),
            "{address}: {answer}"
        );
        assert!(answer.ends_with(
            "reef answers over HTTPS only: https://localhost:11180/plans/reef/central?node=C1\n"
        ));
        // and a request naming no host, which has nowhere to go, is told to call https
        let answer = plain_answer(address, "GET / HTTP/1.0\r\n\r\n").await?;
        assert!(
            answer.starts_with("HTTP/1.1 400 Bad Request\r\n"),
            "{answer}"
        );
        assert!(answer.contains("HTTPS only"), "{answer}");
    }
    // a write, as an HTTP client sends it, is sent on with its method and body kept
    let plain = Client::new(format!("http://{}", ax.address));
    let request = plain
        .request(Method::POST, &paths::nodes(&ax.plan))
        .json(&work("C1"));
    let response = plain.raw(request).await?;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    let location = response
        .headers()
        .get(LOCATION)
        .and_then(|location| location.to_str().ok())
        .map(str::to_string);
    assert_eq!(
        location,
        Some(format!("https://{}{}", ax.address, paths::nodes(&ax.plan)))
    );
    // and the same port answers over HTTPS beside it, as if nothing happened
    let (status, _): (_, Me) = ax.client.get(paths::ME).await?;
    assert_eq!(status, StatusCode::OK);
    Ok(())
}

/// With no certificate configured, as one person's server on localhost runs, the loopback port
/// serves HTTPS over HTTP/2 with reef's own certificate, and the CLI on the host calls it
/// trusting reef's own CA with no `ca` named
///
/// # Arguments
///
/// * `fx` - The fixture, served with the case's own user signed in
pub async fn this_hosts_port_serves_the_cli_over_https<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api().await?;
    // a client trusting reef's own CA, offering HTTP/2, as a browser that trusts it does
    let read = ax
        .client
        .raw(ax.client.request(Method::GET, paths::ME))
        .await?;
    assert_eq!(
        (read.status(), read.version()),
        (StatusCode::OK, Version::HTTP_2)
    );
    // the CLI on the host, its config naming the address and where reef keeps its CA alone
    let conf = ax.dir.join("cli.toml");
    std::fs::write(&conf, ax.cli_config())?;
    let mut signed = reef::Conf::load(Some(&conf))?;
    signed.credentials = Some(ax.credentials.clone());
    let cli = reef::Client::new(&signed)?;
    assert_eq!(cli.base(), format!("https://{}", ax.address));
    let me = cli.me().await?;
    assert!(me.required, "{me:?}");
    assert_eq!(me.user.map(|user| user.name).as_deref(), Some(TESTER));
    // and with no CA to trust, it says what to trust rather than that nothing is running
    let mut bare = reef::Conf::load(Some(&conf))?;
    bare.api.certs = Some(ax.dir.join("no-certs-here"));
    let refused = reef::Client::new(&bare)?
        .me()
        .await
        .expect_err("an untrusted certificate was trusted")
        .to_string();
    assert!(refused.contains("certificate"), "{refused}");
    assert!(refused.contains("`[api] ca`"), "{refused}");
    assert!(!refused.contains("isn't running"), "{refused}");
    Ok(())
}

/// With sign-in on, only an admin registers a project by a directory on the service's host or
/// a path a remote names there, a user who isn't one refused before the path is looked at
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn only_an_admin_registers_what_is_on_the_host<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    // ada, the first user and an admin, and bob, who isn't
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    let (status, _): (_, UserAdded) = ada.post(paths::USERS, &new_user("bob", false)).await?;
    assert_eq!(status, StatusCode::CREATED);
    let bob = signed_in(&ax, "bob").await?;
    // a repo of its own, and one published to a bare remote on this host
    let repo = git::repo(&ax.dir.join("here"))?;
    let (bare, _) = git::published(&ax.dir.join("up"), &[("README.md", "# Up\n")])?;
    let url = format!("file://{}", bare.display());
    // bob may name none of them, however the path is written, nor one that isn't there
    let on_host = [
        NewProject::dir("here", repo.clone()),
        NewProject::dir("nowhere", ax.dir.join("nowhere")),
        NewProject::remote("up", url.clone(), None),
        NewProject::remote("bare", bare.display().to_string(), None),
    ];
    for new in &on_host {
        let (status, error): (_, ApiError) = bob.post(paths::PROJECTS, new).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::FORBIDDEN, ErrorCode::Forbidden),
            "{}: {}",
            new.name,
            error.message
        );
        assert!(error.message.contains("only an admin"), "{}", error.message);
    }
    // and nothing was registered
    let (_, projects): (_, Vec<Project>) = ada.get(paths::PROJECTS).await?;
    assert_eq!(projects.len(), 1, "{projects:?}");
    // ada may name both
    for new in [
        NewProject::dir("here", repo),
        NewProject::remote("up", url, None),
    ] {
        let (status, added): (_, AddedProject) = ada.post(paths::PROJECTS, &new).await?;
        assert_eq!(status, StatusCode::CREATED, "{}: {added:?}", new.name);
    }
    Ok(())
}

/// Only the project's registrant or an admin makes or removes its push secret: a user who
/// didn't register it is refused 403, one signed in as nobody 401, and the user who registered
/// it, or an admin, makes and removes it (C78)
///
/// # Arguments
///
/// * `fx` - The fixture to serve
pub async fn only_its_registrant_or_an_admin_sets_a_push_secret<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    // ada, the first user and an admin, and bob and carol, who aren't
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    let mut users = Vec::new();
    for name in ["bob", "carol"] {
        let (status, added): (_, UserAdded) =
            ada.post(paths::USERS, &new_user(name, false)).await?;
        let UserAdded::Added(user) = added else {
            anyhow::bail!("adding `{name}`: {status}");
        };
        users.push(user);
    }
    let bob = signed_in(&ax, "bob").await?;
    let carol = signed_in(&ax, "carol").await?;
    // a remote project bob registered, kept as a registration from a host he may name keeps it
    let kept = KeptRemote {
        url: "https://forge.example/bob/shop.git".to_string(),
        branch: "main".to_string(),
        clone: ax.dir.join("clones").join("shop.1.git"),
        commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        fetched_at: 1,
        branches: Default::default(),
        push_secret: None,
        token: None,
    };
    let author = Author::signed(Some(&users[0]), Writer::User);
    let added = ax
        .service
        .store()
        .add_remote_project("shop", kept, &author)
        .await?;
    assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
    let secret = paths::push_secret("shop");
    // carol, who didn't register it, may neither make its secret nor remove it
    for method in [Method::PUT, Method::DELETE] {
        let (status, error): (_, ApiError) =
            carol.send::<(), _>(method.clone(), &secret, None).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::FORBIDDEN, ErrorCode::Forbidden),
            "{method}: {}",
            error.message
        );
        assert!(
            error
                .message
                .contains("only the user who registered `shop`"),
            "{}",
            error.message
        );
        // and nor may a caller signed in as nobody
        let (status, _): (_, ApiError) = ax
            .client
            .unsigned()
            .send::<(), _>(method, &secret, None)
            .await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // bob makes it, ada makes it again over his, and bob removes hers
    let (status, made): (_, PushSecret) = bob.send::<(), _>(Method::PUT, &secret, None).await?;
    assert_eq!(status, StatusCode::OK, "{made:?}");
    assert!(
        matches!(
            made,
            PushSecret::Made {
                replaced: false,
                ..
            }
        ),
        "{made:?}"
    );
    let (status, made): (_, PushSecret) = ada.send::<(), _>(Method::PUT, &secret, None).await?;
    assert_eq!(status, StatusCode::OK, "{made:?}");
    assert!(
        matches!(made, PushSecret::Made { replaced: true, .. }),
        "{made:?}"
    );
    let (status, removed): (_, PushSecret) =
        bob.send::<(), _>(Method::DELETE, &secret, None).await?;
    assert_eq!(
        (status, removed),
        (StatusCode::OK, PushSecret::Removed { was_set: true })
    );
    Ok(())
}

/// Only a remote project's registrant or an admin sets or removes its token: another user is
/// refused, as is a caller signed in as nobody, and the listing says who set it (C159)
///
/// # Arguments
///
/// * `fx` - The store, its project and plan
pub async fn only_its_registrant_or_an_admin_sets_a_token<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{NewToken, TokenSet};
    let ax = fx.api_signing_in().await?;
    // ada, the first user and an admin, and bob and carol, who aren't
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    let mut users = Vec::new();
    for name in ["bob", "carol"] {
        let (status, added): (_, UserAdded) =
            ada.post(paths::USERS, &new_user(name, false)).await?;
        let UserAdded::Added(user) = added else {
            anyhow::bail!("adding `{name}`: {status}");
        };
        users.push(user);
    }
    let bob = signed_in(&ax, "bob").await?;
    let carol = signed_in(&ax, "carol").await?;
    // a private repo on a forge, which bob registered
    let (bare, _) = git::published(&ax.dir.join("shop"), &[("README.md", "# Shop\n")])?;
    let forge = super::forge::Forge::serve(&bare, "glpat-shop").await?;
    let kept = KeptRemote {
        url: forge.url.clone(),
        branch: "main".to_string(),
        clone: ax.dir.join("clones").join("shop.1.git"),
        commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        fetched_at: 1,
        branches: Default::default(),
        push_secret: None,
        token: None,
    };
    let author = Author::signed(Some(&users[0]), Writer::User);
    let added = ax
        .service
        .store()
        .add_remote_project("shop", kept, &author)
        .await?;
    assert!(matches!(added, AddedProject::Added(_)), "{added:?}");
    let token = paths::project_token("shop");
    let new = NewToken::new("glpat-shop", None);
    // carol, who didn't register it, may neither set its token nor remove it
    for method in [Method::PUT, Method::DELETE] {
        let body = (method == Method::PUT).then_some(&new);
        let (status, error): (_, ApiError) = carol.send(method.clone(), &token, body).await?;
        assert_eq!(
            (status, error.code),
            (StatusCode::FORBIDDEN, ErrorCode::Forbidden),
            "{method}: {}",
            error.message
        );
        assert!(
            error.message.contains(
                "only the user who registered `shop`, or an admin of reef, may set its token"
            ),
            "{}",
            error.message
        );
        // and nor may a caller signed in as nobody
        let (status, _): (_, ApiError) = ax.client.unsigned().send(method, &token, body).await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // bob sets it, and the listing says he did
    let (status, set): (_, TokenSet) = bob.put(&token, &new).await?;
    assert_eq!(
        (status, set),
        (StatusCode::OK, TokenSet::Set { replaced: false })
    );
    let set_by = |projects: Vec<Project>| {
        projects
            .into_iter()
            .find(|project| project.name == "shop")
            .and_then(|project| project.remote?.token)
            .and_then(|token| token.set_by.user)
    };
    let (_, projects): (_, Vec<Project>) = carol.get(paths::PROJECTS).await?;
    assert_eq!(set_by(projects).as_deref(), Some("bob"));
    // ada sets it again over his, as an admin may
    let (status, set): (_, TokenSet) = ada.put(&token, &new).await?;
    assert_eq!(
        (status, set),
        (StatusCode::OK, TokenSet::Set { replaced: true })
    );
    let (_, projects): (_, Vec<Project>) = bob.get(paths::PROJECTS).await?;
    assert_eq!(set_by(projects).as_deref(), Some("ada"));
    // and bob removes hers
    let (status, removed): (_, TokenSet) = bob.send::<(), _>(Method::DELETE, &token, None).await?;
    assert_eq!(
        (status, removed),
        (StatusCode::OK, TokenSet::Removed { was_set: true })
    );
    // who may set it is who the service says manages it, and nobody else
    /// The asker a user is, signed in
    ///
    /// # Arguments
    ///
    /// * `user` - The user
    fn asker(user: &reef_api::User) -> Asker<'_> {
        Asker {
            user: Some(user),
            ..Asker::default()
        }
    }
    let ada_user = ax
        .service
        .store()
        .users()
        .await?
        .into_iter()
        .find(|stored| stored.user.name == "ada")
        .map(|stored| stored.user)
        .expect("ada is a user");
    assert!(ax.service.may_manage("shop", asker(&ada_user)).await);
    assert!(ax.service.may_manage("shop", asker(&users[0])).await);
    assert!(!ax.service.may_manage("shop", asker(&users[1])).await);
    assert!(!ax.service.may_manage("shop", Asker::default()).await);
    Ok(())
}

/// Signs a user in through the JSON API with a password, returning the answer's status and the
/// token issued, if one was
///
/// # Arguments
///
/// * `ax` - The served service
/// * `name` - The user's name
/// * `password` - The password tried
async fn try_sign_in<B: Backend + 'static>(
    ax: &Ax<B>,
    name: &str,
    password: &str,
) -> anyhow::Result<(StatusCode, Option<String>)> {
    let request = SignIn {
        name: name.to_string(),
        password: password.to_string(),
        label: Some(format!("{name}'s case")),
    };
    let response = ax
        .client
        .raw(
            ax.client
                .request(Method::POST, paths::TOKENS)
                .json(&request),
        )
        .await?;
    let status = response.status();
    // a token only with a 201
    let token = match status == StatusCode::CREATED {
        true => Some(response.json::<IssuedToken>().await?.token),
        false => None,
    };
    Ok((status, token))
}

/// Adds a user as the admin a client signs in, with the cases' password
///
/// # Arguments
///
/// * `admin` - A client signed in as an admin
/// * `name` - The new user's name
/// * `is_admin` - Whether they are to be an admin
async fn add_by(admin: &Client, name: &str, is_admin: bool) -> anyhow::Result<()> {
    let (status, added): (_, UserAdded) =
        admin.post(paths::USERS, &new_user(name, is_admin)).await?;
    anyhow::ensure!(
        status == StatusCode::CREATED,
        "adding `{name}` answered {status}: {added:?}"
    );
    Ok(())
}

/// The id a listing shows a token by
///
/// # Arguments
///
/// * `token` - The token
fn id_of(token: &str) -> String {
    token_hash(token)[..reef_api::user::TOKEN_ID_LEN].to_string()
}

/// Whether a token still signs anyone in, as `/api/v1/me` says
///
/// # Arguments
///
/// * `ax` - The served service
/// * `token` - The token
async fn signs_in<B: Backend + 'static>(ax: &Ax<B>, token: &str) -> anyhow::Result<bool> {
    let (_, me): (_, Me) = ax.client.signed(token).get(paths::ME).await?;
    Ok(me.user.is_some())
}

/// A token revoked by its id signs nothing in at once, though it was looked up a moment before,
/// whether its user or an admin revokes it, and a browser's cookie as well as a terminal's
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn a_revoked_token_signs_nothing_in<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    // two terminals of bob's, each looked up so the service trusts it for a while
    let (_, first) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let (_, second) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let (first, second) = (first.expect("bob signs in"), second.expect("bob signs in"));
    assert!(signs_in(&ax, &first).await? && signs_in(&ax, &second).await?);
    // bob revokes his second by its id, from his first, and it stops at once
    let bob = ax.client.signed(&first);
    let response = bob
        .raw(bob.request(Method::DELETE, &paths::token(&id_of(&second))))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let revoked: SignedOut = response.json().await?;
    assert!(revoked.revoked);
    is_refused(
        ax.client.signed(&second).open(paths::PROJECTS).await?,
        "a revoked token",
    )
    .await?;
    assert!(!signs_in(&ax, &second).await?);
    // revoked again, it is nothing of his
    let response = bob
        .raw(bob.request(Method::DELETE, &paths::token(&id_of(&second))))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    // an admin revokes his first, and a write with it is refused
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::token(&id_of(&first))))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let request = bob
        .request(Method::POST, &paths::nodes(&ax.plan))
        .json(&work("C9"));
    is_refused(bob.raw(request).await?, "a write with a revoked token").await?;
    // a browser's cookie revoked by its id sends the browser back to sign in
    let form = ax
        .client
        .request(Method::POST, paths::SIGN_IN)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(format!(
            "name=bob&password={}&next=%2F",
            PASSWORD.replace(' ', "+")
        ));
    let signed = ax.client.raw(form).await?;
    let cookie = set_cookie(&signed).expect("the form sets a cookie");
    let token = cookie
        .split(';')
        .next()
        .and_then(|pair| pair.split_once('='))
        .map(|(_, token)| token.to_string())
        .expect("the cookie holds a token");
    let page = |token: &str| {
        ax.client
            .request(Method::GET, "/")
            .header(ACCEPT, "text/html")
            .header(COOKIE, format!("{SIGN_IN_COOKIE}={token}"))
    };
    let (_, listed): (_, Vec<TokenInfo>) = ada.get(&paths::tokens_of("bob")).await?;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].kind, TokenKind::Browser);
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::token(&listed[0].id)))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let sent_back = ax.client.raw(page(&token)).await?;
    assert_eq!(sent_back.status(), StatusCode::SEE_OTHER);
    let location = sent_back
        .headers()
        .get(LOCATION)
        .and_then(|value| value.to_str().ok());
    assert!(
        location.is_some_and(|location| location.starts_with(paths::SIGN_IN)),
        "{location:?}"
    );
    Ok(())
}

/// Repeated wrong passwords are slowed: after the free failures the next sign-in waits, its
/// password unchecked, said as a 429 with how long, while another name signs in, and once the
/// wait passes the right password signs in again
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn repeated_wrong_passwords_are_slowed<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    // five wrong passwords are each told so
    for _ in 0..5 {
        let (status, _) = try_sign_in(&ax, "bob", "not the password").await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // then even the right one waits, told how long
    let request = SignIn {
        name: "bob".to_string(),
        password: PASSWORD.to_string(),
        label: None,
    };
    let response = ax
        .client
        .raw(
            ax.client
                .request(Method::POST, paths::TOKENS)
                .json(&request),
        )
        .await?;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry = response
        .headers()
        .get(RETRY_AFTER)
        .map(|value| value.to_str().unwrap_or_default().to_string());
    assert_eq!(retry.as_deref(), Some("1"));
    let error: ApiError = response.json().await?;
    assert_eq!(
        (error.code, error.retry_after),
        (ErrorCode::TooManyTries, Some(1))
    );
    assert!(
        error.message.contains("try again in 1 s"),
        "{}",
        error.message
    );
    // and the browser's form says the same, with the page again
    let form = ax
        .client
        .request(Method::POST, paths::SIGN_IN)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .body(format!(
            "name=bob&password={}&next=%2F",
            PASSWORD.replace(' ', "+")
        ));
    let page = ax.client.raw(form).await?;
    assert_eq!(page.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(page.headers().contains_key(RETRY_AFTER));
    assert!(set_cookie(&page).is_none());
    assert!(page.text().await?.contains("try again in"));
    // another name signs in meanwhile, from the same address
    let (status, _) = try_sign_in(&ax, "ada", PASSWORD).await?;
    assert_eq!(status, StatusCode::CREATED);
    // once the wait passes, the right password signs bob in, and his failures are forgotten
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let (status, token) = try_sign_in(&ax, "bob", PASSWORD).await?;
    assert_eq!(status, StatusCode::CREATED);
    assert!(token.is_some());
    let (status, _) = try_sign_in(&ax, "bob", "not the password").await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    Ok(())
}

/// A user changes their own password with their current one, keeping their tokens, and an
/// admin sets another's, revoking theirs; nobody else sets anyone's
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn passwords_are_changed_by_their_user_or_set_by_an_admin<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let (_, bob_token) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let bob_token = bob_token.expect("bob signs in");
    let bob = ax.client.signed(&bob_token);
    let change = |current: Option<&str>, password: &str| PasswordChange {
        current: current.map(str::to_string),
        password: password.to_string(),
    };
    let new = "a newer horse battery";
    // his own needs his current password, right, and a new one the service keeps
    let (status, error): (_, ApiError) = bob
        .put(&paths::user_password("bob"), &change(None, new))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::BAD_REQUEST, ErrorCode::BadRequest)
    );
    let wrong = change(Some("not the password"), new);
    let (status, error): (_, ApiError) = bob.put(&paths::user_password("bob"), &wrong).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::FORBIDDEN, ErrorCode::Forbidden)
    );
    let empty = change(Some(PASSWORD), "");
    let (status, _): (_, ApiError) = bob.put(&paths::user_password("bob"), &empty).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // with it, the new one signs him in, the old one doesn't, and his token still does
    let (status, changed): (_, PasswordChanged) = bob
        .put(&paths::user_password("bob"), &change(Some(PASSWORD), new))
        .await?;
    assert_eq!((status, changed.revoked), (StatusCode::OK, 0));
    assert_eq!(
        try_sign_in(&ax, "bob", PASSWORD).await?.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(try_sign_in(&ax, "bob", new).await?.0, StatusCode::CREATED);
    assert!(signs_in(&ax, &bob_token).await?);
    // he sets nobody else's, and nobody signed in sets any
    let (status, error): (_, ApiError) = bob
        .put(&paths::user_password("ada"), &change(None, new))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::FORBIDDEN, ErrorCode::Forbidden)
    );
    let request = ax
        .client
        .request(Method::PUT, &paths::user_password("bob"))
        .json(&change(Some(new), PASSWORD));
    is_refused(
        ax.client.raw(request).await?,
        "an anonymous password change",
    )
    .await?;
    // an admin sets his, needing no current one, and both his tokens stop
    let (status, changed): (_, PasswordChanged) = ada
        .put(&paths::user_password("bob"), &change(None, PASSWORD))
        .await?;
    assert_eq!((status, changed.revoked), (StatusCode::OK, 2));
    assert!(!signs_in(&ax, &bob_token).await?);
    assert_eq!(
        try_sign_in(&ax, "bob", new).await?.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        try_sign_in(&ax, "bob", PASSWORD).await?.0,
        StatusCode::CREATED
    );
    // and a user nobody has is said so, to an admin
    let (status, error): (_, ApiError) = ada
        .put(&paths::user_password("nobody"), &change(None, new))
        .await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::NOT_FOUND, ErrorCode::NotFound)
    );
    // an admin's own is their own, and needs their current one
    let (status, _): (_, ApiError) = ada
        .put(&paths::user_password("ada"), &change(None, new))
        .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    Ok(())
}

/// An admin removes a user, whose tokens stop at once; the last admin stays; nobody else removes
/// anyone; and a new user of the same name is signed in by no token of the old one's
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn an_admin_removes_a_user_and_their_tokens<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    add_by(&ada, "carol", false).await?;
    let (_, bob_token) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let bob_token = bob_token.expect("bob signs in");
    assert!(signs_in(&ax, &bob_token).await?);
    // a user who isn't an admin removes nobody, and nobody signed in is told to sign in
    let carol = signed_in(&ax, "carol").await?;
    let response = carol
        .raw(carol.request(Method::DELETE, &paths::user("bob")))
        .await?;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let error: ApiError = response.json().await?;
    assert_eq!(error.code, ErrorCode::Forbidden);
    assert!(signs_in(&ax, &bob_token).await?);
    let request = ax.client.request(Method::DELETE, &paths::user("bob"));
    is_refused(ax.client.raw(request).await?, "an anonymous removal").await?;
    // an admin removes bob, and his token, trusted a moment ago, stops at once
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::user("bob")))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let removed: UserRemoved = response.json().await?;
    assert_eq!(removed, UserRemoved::Removed { revoked: 1 });
    assert!(!signs_in(&ax, &bob_token).await?);
    assert_eq!(
        try_sign_in(&ax, "bob", PASSWORD).await?.0,
        StatusCode::UNAUTHORIZED
    );
    // gone, he is said so
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::user("bob")))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        response.json::<UserRemoved>().await?,
        UserRemoved::NoSuchUser
    );
    // the last admin stays, until there is another
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::user("ada")))
        .await?;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(
        response.json::<UserRemoved>().await?,
        UserRemoved::LastAdmin
    );
    // a token kept for a bob before the new bob was added signs the new one in no more
    let stale = format!("{}{}", reef_api::user::TOKEN_PREFIX, "5a".repeat(32));
    ax.service
        .store()
        .keep_token(
            &token_hash(&stale),
            "bob",
            TokenKind::Cli,
            "an old bob's",
            None,
        )
        .await?;
    tokio::time::sleep(Duration::from_millis(5)).await;
    add_by(&ada, "bob", false).await?;
    assert!(!signs_in(&ax, &stale).await?);
    is_refused(
        ax.client.signed(&stale).open(paths::PROJECTS).await?,
        "an old bob's token",
    )
    .await?;
    assert_eq!(ax.service.store().token(&token_hash(&stale)).await?, None);
    // and the new bob signs in with his own
    assert_eq!(
        try_sign_in(&ax, "bob", PASSWORD).await?.0,
        StatusCode::CREATED
    );
    Ok(())
}

/// Everyone lists their own tokens, oldest first, the one sent marked and no token shown, and
/// only an admin lists or revokes another user's
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn tokens_are_listed_and_revoked_by_their_user<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let (_, first) = try_sign_in(&ax, "bob", PASSWORD).await?;
    tokio::time::sleep(Duration::from_millis(5)).await;
    let (_, second) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let (first, second) = (first.expect("bob signs in"), second.expect("bob signs in"));
    // bob's own, from his second, oldest first, the second marked and no token in the answer
    let bob = ax.client.signed(&second);
    let response = bob.raw(bob.request(Method::GET, paths::TOKENS)).await?;
    assert_eq!(response.status(), StatusCode::OK);
    let text = response.text().await?;
    assert!(!text.contains(&first) && !text.contains(&second), "{text}");
    let listed: Vec<TokenInfo> = serde_json::from_str(&text)?;
    let seen: Vec<_> = listed
        .iter()
        .map(|token| {
            (
                token.id.clone(),
                token.user.as_str(),
                token.kind,
                token.label.as_str(),
                token.current,
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (id_of(&first), "bob", TokenKind::Cli, "bob's case", false),
            (id_of(&second), "bob", TokenKind::Cli, "bob's case", true),
        ]
    );
    // he lists nobody else's, and nobody signed in lists any
    let (status, error): (_, ApiError) = bob.get(&paths::tokens_of("ada")).await?;
    assert_eq!(
        (status, error.code),
        (StatusCode::FORBIDDEN, ErrorCode::Forbidden)
    );
    is_refused(ax.client.open(paths::TOKENS).await?, "an anonymous listing").await?;
    // nor revokes another's: an admin's token is no token of his
    let (_, ada_tokens): (_, Vec<TokenInfo>) = ada.get(paths::TOKENS).await?;
    assert_eq!(ada_tokens.len(), 1);
    assert!(ada_tokens[0].current);
    let response = bob
        .raw(bob.request(Method::DELETE, &paths::token(&ada_tokens[0].id)))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let (_, still): (_, Vec<TokenInfo>) = ada.get(paths::TOKENS).await?;
    assert_eq!(still.len(), 1);
    // an id of no shape names nothing
    let response = bob
        .raw(bob.request(Method::DELETE, &paths::token("zz")))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    // an admin lists bob's, marking none, and revokes one
    let (status, bobs): (_, Vec<TokenInfo>) = ada.get(&paths::tokens_of("bob")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bobs.len(), 2);
    assert!(bobs.iter().all(|token| !token.current));
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::token(&id_of(&first))))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let (_, left): (_, Vec<TokenInfo>) = bob.get(paths::TOKENS).await?;
    assert_eq!(
        left.iter()
            .map(|token| token.id.clone())
            .collect::<Vec<_>>(),
        [id_of(&second)]
    );
    Ok(())
}

/// Reads a change stream until it ends, or until a while passes, returning whether it ended
///
/// # Arguments
///
/// * `stream` - The stream's answer
/// * `within` - How long to wait for its end
async fn ends(stream: &mut reqwest::Response, within: Duration) -> anyhow::Result<bool> {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        // each chunk read, until none is left or the wait is over
        match tokio::time::timeout_at(deadline, stream.chunk()).await {
            Ok(Ok(Some(_))) => {}
            Ok(Ok(None)) => return Ok(true),
            Ok(Err(error)) => return Err(error.into()),
            Err(_) => return Ok(false),
        }
    }
}

/// An open change stream ends once its token is revoked, while another's stays open and is
/// sent the changes after
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn a_change_stream_ends_when_its_token_is_revoked<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let (_, bob_token) = try_sign_in(&ax, "bob", PASSWORD).await?;
    let bob_token = bob_token.expect("bob signs in");
    let bob = ax.client.signed(&bob_token);
    // a stream each, open
    let mut bobs = bob.open(paths::CHANGES).await?;
    let mut adas = ada.open(paths::CHANGES).await?;
    assert_eq!(
        (bobs.status(), adas.status()),
        (StatusCode::OK, StatusCode::OK)
    );
    assert!(!ends(&mut bobs, Duration::from_millis(200)).await?);
    // bob's token revoked by an admin ends his stream, at once
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::token(&id_of(&bob_token))))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        ends(&mut bobs, Duration::from_secs(5)).await?,
        "bob's stream outlived his token"
    );
    // and opening another is refused
    is_refused(
        bob.open(paths::CHANGES).await?,
        "a stream with a revoked token",
    )
    .await?;
    // ada's is still open, and is sent the next change
    let (status, _): (_, Checked) = ada.post(&paths::nodes(&ax.plan), &work("C2")).await?;
    assert_eq!(status, StatusCode::OK);
    let chunk = tokio::time::timeout(Duration::from_secs(5), adas.chunk()).await??;
    let chunk = chunk.map(|bytes| String::from_utf8_lossy(&bytes).to_string());
    assert!(
        chunk.as_deref().is_some_and(|text| text.contains("C2")),
        "{chunk:?}"
    );
    Ok(())
}

/// A lost admin is recovered from the store itself: their password set, an admin made of them,
/// their tokens revoked, or a new admin added for a name nobody has
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn the_host_recovers_a_lost_admin<B: Backend + 'static>(fx: Fx<B>) -> anyhow::Result<()> {
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let (_, ada_token) = try_sign_in(&ax, "ada", PASSWORD).await?;
    let ada_token = ada_token.expect("ada signs in");
    // ada's password is lost: recovered, her tokens stop and the new one signs her in
    let new = "a recovered horse battery";
    let recovered = ax.service.recover_admin("ada", new.to_string()).await?;
    assert_eq!(
        recovered,
        Recovered::Reset {
            revoked: 2,
            was_admin: true
        }
    );
    assert!(!signs_in(&ax, &ada_token).await?);
    assert_eq!(
        try_sign_in(&ax, "ada", PASSWORD).await?.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, token) = try_sign_in(&ax, "ada", new).await?;
    assert_eq!(status, StatusCode::CREATED);
    let ada = ax.client.signed(&token.expect("ada signs in"));
    // bob, recovered, is an admin from now on
    let recovered = ax.service.recover_admin("bob", new.to_string()).await?;
    assert_eq!(
        recovered,
        Recovered::Reset {
            revoked: 0,
            was_admin: false
        }
    );
    let (_, users): (_, Vec<User>) = ada.get(paths::USERS).await?;
    let admins: Vec<_> = users
        .iter()
        .filter(|user| user.admin)
        .map(|user| user.name.as_str())
        .collect();
    assert_eq!(admins, ["ada", "bob"]);
    // a name nobody has is added, as an admin
    let recovered = ax.service.recover_admin("zed", new.to_string()).await?;
    assert_eq!(recovered, Recovered::Added);
    let (status, token) = try_sign_in(&ax, "zed", new).await?;
    assert_eq!(status, StatusCode::CREATED);
    let (_, me): (_, Me) = ax
        .client
        .signed(&token.expect("zed signs in"))
        .get(paths::ME)
        .await?;
    assert!(me.user.is_some_and(|user| user.admin));
    // a password the service can't keep is refused, and changes nothing
    let refused = ax
        .service
        .recover_admin("ada", String::new())
        .await
        .expect_err("kept an empty password");
    assert!(
        refused.downcast_ref::<Unkeepable>().is_some(),
        "{refused:#}"
    );
    assert_eq!(try_sign_in(&ax, "ada", new).await?.0, StatusCode::CREATED);
    Ok(())
}

/// The `reef` a case's service hands its users: a fake client in the case's own directory,
/// stamped with a commit and its time, read as the service reads a release's
///
/// # Arguments
///
/// * `fx` - The fixture, whose directory holds the client
async fn served_client<B: Backend>(fx: &Fx<B>) -> anyhow::Result<Served> {
    let build = stamped("dc5e68cd25c95db18f885357f505e97af24175f9", 1_795_800_000);
    let path = fake_client(&fx.dir.join("release/bin/reef"), &build)?;
    Served::read(&path).await
}

/// A service handing its users a client says its build and sends its bytes, as a release's, and
/// names the build on every answer the API gives, its refusals and errors too
///
/// # Arguments
///
/// * `fx` - The fixture, served with the case's own user signed in
pub async fn the_served_client_is_its_build_its_bytes_and_a_header<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let served = served_client(&fx).await?;
    let ax = fx.api_serving(served.clone()).await?;
    let named = "dc5e68cd25c95db18f885357f505e97af24175f9 1795800000";
    // its build, as the client said it, named in the answer's header too
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, paths::CLIENT))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[paths::CLIENT_HEADER], named);
    let build: Build = response.json().await?;
    assert_eq!(build, served.build);
    // its bytes, whole, as a file to save
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, paths::CLIENT_BINARY))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers().clone();
    assert_eq!(headers[CONTENT_TYPE], "application/octet-stream");
    assert_eq!(headers[CONTENT_LENGTH], served.size.to_string());
    assert_eq!(
        headers[CONTENT_DISPOSITION],
        "attachment; filename=\"reef\""
    );
    let bytes = response.bytes().await?;
    assert_eq!(bytes.as_ref(), std::fs::read(&served.path)?.as_slice());
    // and every other answer names it, a listing, a write and an error alike
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, paths::PROJECTS))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[paths::CLIENT_HEADER], named);
    let response = ax
        .client
        .raw(
            ax.client
                .request(Method::POST, &paths::nodes(&ax.plan))
                .json(&work("C1")),
        )
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[paths::CLIENT_HEADER], named);
    let missing = paths::node(&ax.plan, "C404");
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, &missing))
        .await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(response.headers()[paths::CLIENT_HEADER], named);
    Ok(())
}

/// Both client routes answer a caller with no token on a server that asks every caller to sign
/// in, so a new machine fetches `reef` before it can, while the rest still refuse it
///
/// # Arguments
///
/// * `fx` - The fixture, served with the case's own user, whom the case's calls don't sign in
pub async fn the_client_routes_answer_without_a_token<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let served = served_client(&fx).await?;
    let ax = fx.api_serving(served.clone()).await?;
    // a caller who hasn't signed in
    let anyone = ax.client.unsigned();
    // no token sent, and both answer
    let (status, build): (_, Build) = anyone.get(paths::CLIENT).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(build, served.build);
    let response = ax
        .client
        .raw(anyone.request(Method::GET, paths::CLIENT_BINARY))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.bytes().await?.len() as u64, served.size);
    // a HEAD of either too, as a download's first look
    let response = ax
        .client
        .raw(anyone.request(Method::HEAD, paths::CLIENT_BINARY))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    // but only those: the plan still asks who is calling
    let (status, error): (_, ApiError) = anyone.get(paths::PROJECTS).await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(error.code, ErrorCode::Unauthorized);
    // and a write to either is no read
    let response = ax
        .client
        .raw(anyone.request(Method::POST, paths::CLIENT_BINARY))
        .await?;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    Ok(())
}

/// A service handing its users no client says so on its route, and names no build on any answer
///
/// # Arguments
///
/// * `fx` - The fixture, served with the case's own user signed in
pub async fn with_no_client_the_route_says_not_found<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    let ax = fx.api().await?;
    // the build's route, and the bytes', are not found, naming the key that would serve one
    let (status, error): (_, ApiError) = ax.client.get(paths::CLIENT).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(
        error.message.contains("`[client] reef`"),
        "{}",
        error.message
    );
    let (status, _): (_, ApiError) = ax.client.get(paths::CLIENT_BINARY).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // and no answer names a build
    let response = ax
        .client
        .raw(ax.client.request(Method::GET, paths::PROJECTS))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(paths::CLIENT_HEADER).is_none());
    Ok(())
}

/// A loop's edit by a user, which must be written, and the loop as it now stands
///
/// # Arguments
///
/// * `who` - The user's client
/// * `pane` - The pane whose loop it changes
/// * `edit` - The change
async fn loop_edited(
    who: &Client,
    pane: reef_api::Pane,
    edit: reef_api::LoopEdit,
) -> anyhow::Result<reef_api::Loop> {
    let asked = reef_api::EditLoop { pane, edit };
    let (status, edited): (_, reef_api::LoopEdited) = who.post(paths::LOOPS, &asked).await?;
    match edited {
        reef_api::LoopEdited::Started { r#loop } | reef_api::LoopEdited::Edited { r#loop } => {
            Ok(r#loop)
        }
        other => anyhow::bail!("the loop edit answered {status}: {other:?}"),
    }
}

/// A user's own notes are theirs alone: they read them under every plan of every project, and
/// no other user's read, list or history returns them, nor anyone's not signed in (C168)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn personal_notes_are_their_users_alone<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{
        HistoryPage, NoteEdit, NoteEdited, NoteListing, NoteScope, NotesOf, StoredNote,
    };
    // a second project with a plan of its own, beside `reef/central`
    let repo = git::repo(&fx.dir.join("app"))?;
    let ax = fx.api_signing_in().await?;
    let store = ax.service.store();
    store.add_project("app", &repo, &reef_api::NOBODY).await?;
    let app = PlanName::new("app", "main")?;
    store.add_plan(&app, &reef_api::NOBODY).await?;
    // ada and bob, each signed in
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    // ada keeps a note of her own
    let way = reef_model::NoteSpec {
        name: "my-way".to_string(),
        note_type: "feedback".to_string(),
        description: "Plan in plan mode".to_string(),
        ..reef_model::NoteSpec::default()
    };
    let put = NoteEdit::Put {
        note: way.clone(),
        read: None,
    };
    let (status, edited): (_, NoteEdited) = ada.post(paths::MY_NOTES, &put).await?;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    // which she reads as her own, and under each plan of each project
    let (status, hers): (_, NoteListing) = ada.get(paths::MY_NOTES).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(hers.notes.len(), 1);
    assert_eq!(
        (hers.notes[0].note.clone(), hers.notes[0].scope),
        (way.clone(), NoteScope::Mine)
    );
    for plan in [&ax.plan, &app] {
        let (status, under): (_, NoteListing) =
            ada.get(&paths::notes_of(NotesOf::Plan(plan))).await?;
        assert_eq!(status, StatusCode::OK, "{plan}");
        assert_eq!(under.notes, hers.notes, "{plan}");
        let (status, read): (_, StoredNote) = ada
            .get(&paths::note_of(NotesOf::Plan(plan), "my-way"))
            .await?;
        assert_eq!(
            (status, read.scope),
            (StatusCode::OK, NoteScope::Mine),
            "{plan}"
        );
    }
    let (_, told): (_, HistoryPage) = ada
        .get(&paths::note_history_of(NotesOf::Mine, "my-way"))
        .await?;
    assert_eq!(told.edits.len(), 1);
    // while bob's read, listing and history never return it
    let (status, his): (_, NoteListing) = bob.get(paths::MY_NOTES).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(his.notes.is_empty());
    let (status, _): (_, ApiError) = bob.get(&paths::note_of(NotesOf::Mine, "my-way")).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for plan in [&ax.plan, &app] {
        let (status, under): (_, NoteListing) =
            bob.get(&paths::notes_of(NotesOf::Plan(plan))).await?;
        assert_eq!(status, StatusCode::OK, "{plan}");
        assert!(under.notes.is_empty(), "{plan}: {under:?}");
        let (status, _): (_, ApiError) = bob
            .get(&paths::note_of(NotesOf::Plan(plan), "my-way"))
            .await?;
        assert_eq!(status, StatusCode::NOT_FOUND, "{plan}");
    }
    let (_, told): (_, HistoryPage) = bob
        .get(&paths::note_history_of(NotesOf::Mine, "my-way"))
        .await?;
    assert!(told.edits.is_empty());
    // nor can he take it out, which reads as no note of his own
    let remove = NoteEdit::Remove {
        name: "my-way".to_string(),
        read: 1,
    };
    let (status, edited): (_, NoteEdited) = bob.post(paths::MY_NOTES, &remove).await?;
    assert_eq!(status, StatusCode::CONFLICT, "{edited:?}");
    // and no one signed in reads or keeps any
    is_refused(ax.client.open(paths::MY_NOTES).await?, "an anonymous read").await?;
    let response = ax
        .client
        .raw(ax.client.request(Method::POST, paths::MY_NOTES).json(&put))
        .await?;
    is_refused(response, "an anonymous put").await?;
    // and hers is still hers, as she left it
    let (_, hers): (_, NoteListing) = ada.get(paths::MY_NOTES).await?;
    assert_eq!(hers.notes.len(), 1);
    Ok(())
}

/// A search over the API is scoped as a read is: a plan's finds its own and its asker's own
/// notes, a project's every plan's, and neither ever another user's own notes; a search that
/// can't be run as asked is a 400, and no one signed in searches (C171). A grep's routes are
/// scoped the same, and a pattern regex can't read is a 400 showing where (C172)
///
/// # Arguments
///
/// * `fx` - The store and its plan
pub async fn searches_find_only_their_askers_notes<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{GrepMatches, GrepQuery};
    use reef_api::{NoteEdit, NoteEdited, NoteScope, SearchHits, SearchOf, SearchQuery};
    let ax = fx.api_signing_in().await?;
    // a second plan of the project, with a node of its own
    let side = PlanName::new(ax.plan.project.as_str(), "side")?;
    ax.service.add_plan(&side, &reef_api::NOBODY).await?;
    let mut node = super::work("S1", 0);
    node.body = "# S1\n\nThe okapi grazes.\n".to_string();
    let puts = vec![reef_api::NodePut::new(node, None)];
    let put = ax.service.put(&side, puts, &reef_api::NOBODY).await?;
    anyhow::ensure!(
        matches!(put, reef_service::Checked::Applied { .. }),
        "not put: {put:?}"
    );
    // ada and bob, each signed in, each keeping a note of their own about okapis
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    for (who, name) in [(&ada, "ada-okapi"), (&bob, "bob-okapi")] {
        let put = NoteEdit::Put {
            note: reef_model::NoteSpec {
                name: name.to_string(),
                note_type: "finding".to_string(),
                description: "Okapis graze".to_string(),
                body: "The okapi is shy.\n".to_string(),
                ..reef_model::NoteSpec::default()
            },
            read: None,
        };
        let (status, edited): (_, NoteEdited) = who.post(paths::MY_NOTES, &put).await?;
        assert_eq!(status, StatusCode::OK, "{edited:?}");
    }
    let query = SearchQuery::new("okapis");
    let plan_search = paths::search_of(SearchOf::Plan(&ax.plan), &query);
    let project_search = paths::search_of(SearchOf::Project(&ax.plan.project), &query);
    // each one's search of the plan finds their own note alone, the other plan's node unseen
    for (who, name) in [(&ada, "note:ada-okapi"), (&bob, "note:bob-okapi")] {
        let (status, found): (_, SearchHits) = who.get(&plan_search).await?;
        assert_eq!(status, StatusCode::OK);
        let links: Vec<(&str, NoteScope)> = found
            .hits
            .iter()
            .map(|hit| (hit.link.as_str(), hit.scope))
            .collect();
        assert_eq!(links, vec![(name, NoteScope::Mine)]);
        // and their search of every plan finds the other plan's node beside it
        let (status, found): (_, SearchHits) = who.get(&project_search).await?;
        assert_eq!(status, StatusCode::OK);
        let mut links: Vec<&str> = found.hits.iter().map(|hit| hit.link.as_str()).collect();
        links.sort();
        assert_eq!(links, vec!["node:S1", name]);
        let side_hit = found.hits.iter().find(|hit| hit.link == "node:S1");
        assert_eq!(side_hit.and_then(|hit| hit.plan.as_deref()), Some("side"));
    }
    // a filter that names nothing is a bad request, saying what it takes
    let mut bad = query.clone();
    bad.note_type = Some("tip".to_string());
    let (status, error): (_, ApiError) = ada
        .get(&paths::search_of(SearchOf::Plan(&ax.plan), &bad))
        .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        error.message.starts_with("`tip` is no note's type"),
        "{error:?}"
    );
    // as is a status no node has
    let raw = format!("{plan_search}&status=finished-ish");
    let (status, _): (_, ApiError) = ada.get(&raw).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // a plan that isn't listed is a 404
    let nowhere = PlanName::new(ax.plan.project.as_str(), "nowhere")?;
    let (status, _): (_, ApiError) = ada
        .get(&paths::search_of(SearchOf::Plan(&nowhere), &query))
        .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // and no one signed in searches
    is_refused(ax.client.open(&plan_search).await?, "an anonymous search").await?;
    // each one's grep of the plan finds their own note's lines alone, its name and its body, and
    // of every plan the other plan's node first (C172)
    let grep = GrepQuery::new("okapi");
    let plan_grep = paths::grep_of(SearchOf::Plan(&ax.plan), &grep);
    let project_grep = paths::grep_of(SearchOf::Project(&ax.plan.project), &grep);
    for (who, name) in [(&ada, "note:ada-okapi"), (&bob, "note:bob-okapi")] {
        let (status, found): (_, GrepMatches) = who.get(&plan_grep).await?;
        assert_eq!(status, StatusCode::OK);
        let lines: Vec<(&str, usize, NoteScope)> = found
            .documents
            .iter()
            .flat_map(|doc| {
                doc.lines
                    .iter()
                    .map(|line| (doc.link.as_str(), line.number, doc.scope))
            })
            .collect();
        assert_eq!(
            lines,
            vec![(name, 1, NoteScope::Mine), (name, 3, NoteScope::Mine)]
        );
        let (status, found): (_, GrepMatches) = who.get(&project_grep).await?;
        assert_eq!(status, StatusCode::OK);
        let links: Vec<(&str, Option<&str>)> = found
            .documents
            .iter()
            .map(|doc| (doc.link.as_str(), doc.plan.as_deref()))
            .collect();
        assert_eq!(links, vec![("node:S1", Some("side")), (name, None)]);
    }
    // a pattern regex can't read is a bad request, showing where
    let bad = GrepQuery::new("okapi(");
    let (status, error): (_, ApiError) = ada
        .get(&paths::grep_of(SearchOf::Plan(&ax.plan), &bad))
        .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error.message.contains("unclosed group"), "{error:?}");
    assert!(error.message.contains("    okapi(\n"), "{error:?}");
    // and no one signed in greps
    is_refused(ax.client.open(&plan_grep).await?, "an anonymous grep").await?;
    Ok(())
}

/// A user's preferences are their own: only one signed in reads or sets them, a key reef doesn't
/// know, a value its key doesn't take and an override for a project or plan that isn't there are
/// refused and write nothing, an override for a listed plan is kept, each change is logged with
/// its author, and one user's preferences never change how reef works for another, whose holds
/// stay planned
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn preferences_are_checked_and_kept_per_user<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{HistoryPage, LoopEdit, Pane, Preferences, Scope, SetPreference, WorkMode};
    let ax = fx.api_signing_in().await?;
    let plan = ax.plan.clone();
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    // nobody signed in reads or sets any
    is_refused(
        ax.client.open(paths::PREFERENCES).await?,
        "an anonymous read",
    )
    .await?;
    let auto = SetPreference {
        key: "mode".to_string(),
        value: Some("auto".to_string()),
        scope: Scope::Own,
        everyone: false,
    };
    let response = ax
        .client
        .raw(
            ax.client
                .request(Method::PUT, paths::PREFERENCES)
                .json(&auto),
        )
        .await?;
    is_refused(response, "an anonymous set").await?;
    // bob, who set nothing, reads none
    let (status, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(bobs.set.is_empty());
    // a key reef doesn't know, or a value its key doesn't take, is refused saying what it takes
    let refused = [
        (
            SetPreference {
                key: "colour".to_string(),
                ..auto.clone()
            },
            "reef knows no preference `colour`: it knows `mode`",
        ),
        (
            SetPreference {
                value: Some("fast".to_string()),
                ..auto.clone()
            },
            "`mode` takes `plan` or `auto`, not `fast`",
        ),
    ];
    for (set, says) in refused {
        let (status, error): (_, ApiError) = ada.put(paths::PREFERENCES, &set).await?;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{set:?}");
        assert!(error.message.contains(says), "{}", error.message);
    }
    // and so is an override for a project that isn't registered, or a plan it doesn't list
    let elsewhere = [
        Scope::Project {
            project: "nope".to_string(),
        },
        Scope::Plan {
            project: plan.project.clone(),
            plan: "nope".to_string(),
        },
    ];
    for scope in elsewhere {
        let set = SetPreference {
            scope: scope.clone(),
            ..auto.clone()
        };
        let (status, _): (_, ApiError) = ada.put(paths::PREFERENCES, &set).await?;
        assert_eq!(status, StatusCode::NOT_FOUND, "{scope:?}");
    }
    let (_, untouched): (_, Preferences) = ada.get(paths::PREFERENCES).await?;
    assert!(untouched.set.is_empty());
    // ada prefers auto mode, and plan mode again for the case's plan, each naming her
    let (status, set): (_, Preferences) = ada.put(paths::PREFERENCES, &auto).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(set.set[0].set_by.user.as_deref(), Some("ada"));
    let planned = SetPreference {
        value: Some("plan".to_string()),
        scope: Scope::plan(&plan),
        ..auto.clone()
    };
    let (_, set): (_, Preferences) = ada.put(paths::PREFERENCES, &planned).await?;
    assert_eq!(set.mode(&plan), WorkMode::Plan);
    assert_eq!(set.mode(&PlanName::new("reef", "docs")?), WorkMode::Auto);
    // the plan's override cleared, her own holds there
    let clear = SetPreference {
        value: None,
        ..planned.clone()
    };
    let (_, set): (_, Preferences) = ada.put(paths::PREFERENCES, &clear).await?;
    assert_eq!(set.mode(&plan), WorkMode::Auto);
    // each change is in the users' log, with who made it
    let (_, log): (_, HistoryPage) = ada.get(paths::USER_HISTORY).await?;
    let said: Vec<String> = log
        .edits
        .iter()
        .flat_map(|logged| logged.edits.iter())
        .filter_map(|edit| match edit {
            reef_api::Edited::User { name, act } => Some(act.describe(name)),
            _ => None,
        })
        .take(3)
        .collect();
    assert_eq!(
        said,
        [
            "ada cleared `mode` for reef/central",
            "ada set `mode` to `plan` for reef/central",
            "ada set `mode` to `auto`",
        ]
    );
    // bob still reads none
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    assert!(bobs.set.is_empty());
    // so a node ada's loop takes is worked in auto mode, and one bob's takes is planned
    for id in ["C1", "C2"] {
        let (status, checked): (_, Checked) = ada.post(&paths::nodes(&plan), &work(id)).await?;
        assert_eq!(status, StatusCode::OK, "{checked:?}");
    }
    let start = || LoopEdit::Start {
        project: plan.project.clone(),
        plan: Some(plan.plan.clone()),
        session: None,
        width: None,
        opens: None,
        pid: None,
    };
    let hold = |id: &str| LoopEdit::Hold {
        node: Some(plan.node(id).expect("a node's id")),
        members: Vec::new(),
    };
    let (adas, bobs) = (Pane::Claude { pid: 1 }, Pane::Claude { pid: 2 });
    loop_edited(&ada, adas.clone(), start()).await?;
    let held = loop_edited(&ada, adas, hold("C1")).await?;
    assert_eq!(held.auto, vec![plan.node("C1")?]);
    loop_edited(&bob, bobs.clone(), start()).await?;
    let held = loop_edited(&bob, bobs, hold("C2")).await?;
    assert!(held.auto.is_empty());
    assert!(held.unplanned(&plan.node("C2")?));
    Ok(())
}

/// Only an admin sets a preference for everyone working a project or a plan: nobody signed in
/// is told to sign in, a user who isn't an admin is refused whether the plan is there or not, and
/// nothing is written; one for everything, or for a plan not listed, is refused; one set holds for
/// everyone, who read it with who set it, over a user's own for everything; clearing it falls
/// back as clearing a user's own does; and each change is in the admins' log (C151)
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn only_an_admin_sets_preferences_for_everyone<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{Edited, HistoryPage, Preferences, Scope, SetPreference, WorkMode};
    let ax = fx.api_signing_in().await?;
    let plan = ax.plan.clone();
    let in_plan = Scope::plan(&plan);
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    // plan mode for everyone working the case's plan
    let planned = SetPreference {
        key: "mode".to_string(),
        value: Some("plan".to_string()),
        scope: in_plan.clone(),
        everyone: true,
    };
    // nobody signed in is told to sign in
    let response = ax
        .client
        .raw(
            ax.client
                .request(Method::PUT, paths::PREFERENCES)
                .json(&planned),
        )
        .await?;
    is_refused(response, "an anonymous set for everyone").await?;
    // bob, who is no admin, is refused, whether the project is there or not
    let nowhere = Scope::Project {
        project: "nope".to_string(),
    };
    for scope in [in_plan.clone(), nowhere] {
        let set = SetPreference {
            scope: scope.clone(),
            ..planned.clone()
        };
        let (status, error): (_, ApiError) = bob.put(paths::PREFERENCES, &set).await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{scope:?}");
        assert!(
            error
                .message
                .contains("only an admin of reef may set a preference for everyone"),
            "{}",
            error.message
        );
    }
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    assert!(bobs.set.is_empty() && bobs.everyone.is_empty());
    // an admin's for everything, or for a plan not listed, is refused too
    let everything = SetPreference {
        scope: Scope::Own,
        ..planned.clone()
    };
    let (status, error): (_, ApiError) = ada.put(paths::PREFERENCES, &everything).await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        error.message.contains("is set for a project or a plan"),
        "{}",
        error.message
    );
    let unlisted = SetPreference {
        scope: Scope::Plan {
            project: plan.project.clone(),
            plan: "nope".to_string(),
        },
        ..planned.clone()
    };
    let (status, _): (_, ApiError) = ada.put(paths::PREFERENCES, &unlisted).await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, adas): (_, Preferences) = ada.get(paths::PREFERENCES).await?;
    assert!(adas.everyone.is_empty());
    // bob prefers auto mode for everything
    let own = SetPreference {
        key: "mode".to_string(),
        value: Some("auto".to_string()),
        scope: Scope::Own,
        everyone: false,
    };
    let (status, bobs): (_, Preferences) = bob.put(paths::PREFERENCES, &own).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bobs.mode(&plan), WorkMode::Auto);
    // ada sets plan mode for everyone working the plan, which holds for her, who set none
    let (status, adas): (_, Preferences) = ada.put(paths::PREFERENCES, &planned).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(adas.set.is_empty());
    let holds = adas.value("mode", &in_plan);
    assert_eq!((holds.value.as_str(), holds.everyone), ("plan", true));
    // and bob reads it with who set it, over his own there but not elsewhere
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    assert_eq!(bobs.everyone.len(), 1);
    assert_eq!(bobs.everyone[0].scope, in_plan);
    assert_eq!(bobs.everyone[0].set_by.user.as_deref(), Some("ada"));
    assert_eq!(bobs.mode(&plan), WorkMode::Plan);
    assert_eq!(bobs.mode(&PlanName::new("reef", "docs")?), WorkMode::Auto);
    // ada clears it, and bob's own holds again there, as a clear of his own would fall back
    let clear = SetPreference {
        value: None,
        ..planned.clone()
    };
    let (status, adas): (_, Preferences) = ada.put(paths::PREFERENCES, &clear).await?;
    assert_eq!(status, StatusCode::OK);
    assert!(adas.everyone.is_empty());
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    let holds = bobs.value("mode", &in_plan);
    assert_eq!(
        (holds.value.as_str(), holds.from, holds.everyone),
        ("auto", Some(Scope::Own), false)
    );
    // then, with his own cleared too, the default
    let cleared = SetPreference {
        value: None,
        ..own.clone()
    };
    let (_, bobs): (_, Preferences) = bob.put(paths::PREFERENCES, &cleared).await?;
    let holds = bobs.value("mode", &in_plan);
    assert_eq!((holds.value.as_str(), holds.from), ("plan", None));
    // and each of ada's changes is in the admins' log, under her name
    let (_, log): (_, HistoryPage) = ada.get(paths::USER_HISTORY).await?;
    let said: Vec<(String, Option<String>)> = log
        .edits
        .iter()
        .flat_map(|logged| {
            logged
                .edits
                .iter()
                .filter(|edit| matches!(edit, Edited::PreferredForEveryone { .. }))
                .map(|edit| (edit.describe(), logged.author.user.clone()))
        })
        .collect();
    let ada_named = Some("ada".to_string());
    assert_eq!(
        said,
        [
            (
                format!("cleared `mode` for everyone working {plan}"),
                ada_named.clone()
            ),
            (
                format!("set `mode` to `plan` for everyone working {plan}"),
                ada_named
            ),
        ]
    );
    Ok(())
}

/// Only an admin removes a project: nobody signed in is told to sign in and a user who isn't an
/// admin is refused, whether it exists or not; an admin's removal drops every user's overrides
/// for it and its plans, keeps their own, and is named in the admins' log (C79)
///
/// # Arguments
///
/// * `fx` - The fixture, its project `reef` and plan `central` listed, served asking callers to
///   sign in
pub async fn only_an_admin_removes_a_project<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{Edited, HistoryPage, Preferences, ProjectRemoved, Scope, SetPreference};
    let ax = fx.api_signing_in().await?;
    // ada, the first user and an admin, and bob, who isn't, with his own mode and overrides for
    // the project and its plan
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    let central = PlanName::new("reef", "central")?;
    let project = Scope::Project {
        project: "reef".to_string(),
    };
    for (value, scope) in [
        ("auto", Scope::Own),
        ("plan", project),
        ("auto", Scope::plan(&central)),
    ] {
        let set = SetPreference {
            key: "mode".to_string(),
            value: Some(value.to_string()),
            scope,
            everyone: false,
        };
        let (status, _): (_, Preferences) = bob.put(paths::PREFERENCES, &set).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // nobody signed in is told to sign in, and bob is refused, for a project there or not
    for name in ["reef", "nope"] {
        let request = ax.client.request(Method::DELETE, &paths::project(name));
        is_refused(ax.client.raw(request).await?, "an anonymous removal").await?;
        let response = bob
            .raw(bob.request(Method::DELETE, &paths::project(name)))
            .await?;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{name}");
        let error: ApiError = response.json().await?;
        assert_eq!(error.code, ErrorCode::Forbidden);
        assert!(error.message.contains("only an admin"), "{}", error.message);
    }
    let (_, listed): (_, Vec<Project>) = ada.get(paths::PROJECTS).await?;
    assert!(listed.iter().any(|project| project.name == "reef"));
    // ada removes it, and bob keeps his own mode alone
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::project("reef")))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let removed: ProjectRemoved = response.json().await?;
    assert!(matches!(removed, ProjectRemoved::Removed(_)), "{removed:?}");
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    let scopes: Vec<Scope> = bobs.set.into_iter().map(|kept| kept.scope).collect();
    assert_eq!(scopes, [Scope::Own]);
    // and the admins' log names her removal
    let (_, log): (_, HistoryPage) = ada.get(paths::USER_HISTORY).await?;
    let newest = log.edits.first().expect("the log keeps the removal");
    assert_eq!(newest.author.describe().as_deref(), Some("ada"));
    assert_eq!(
        newest.edits,
        [Edited::ProjectRemoved {
            project: "reef".to_string(),
            plans: vec!["central".to_string()],
            nodes: 0,
            remote: None,
        }]
    );
    Ok(())
}

/// Only an admin removes a plan: nobody signed in is told to sign in and a user who isn't an
/// admin is refused, whether it is listed or not; an admin's removal drops every user's override
/// for it, keeps their own, their project's and other plans', and is named in the admins' log
/// (C164)
///
/// # Arguments
///
/// * `fx` - The fixture, its project `reef` and plan `central` listed, served asking callers to
///   sign in
pub async fn only_an_admin_removes_a_plan<B: Backend + 'static>(fx: Fx<B>) -> anyhow::Result<()> {
    use reef_api::{
        AddedPlan, Edited, HistoryPage, NewPlan, PlanRemoved, Preferences, Scope, SetPreference,
    };
    let ax = fx.api_signing_in().await?;
    // ada, the first user and an admin, and bob, who isn't, with his own mode and overrides for
    // the project and each of its two plans
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    let (status, _): (_, AddedPlan) = ada
        .post(&paths::plans("reef"), &NewPlan::new("side"))
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let central = PlanName::new("reef", "central")?;
    let side = PlanName::new("reef", "side")?;
    let project = Scope::Project {
        project: "reef".to_string(),
    };
    for (value, scope) in [
        ("auto", Scope::Own),
        ("plan", project.clone()),
        ("auto", Scope::plan(&central)),
        ("plan", Scope::plan(&side)),
    ] {
        let set = SetPreference {
            key: "mode".to_string(),
            value: Some(value.to_string()),
            scope,
            everyone: false,
        };
        let (status, _): (_, Preferences) = bob.put(paths::PREFERENCES, &set).await?;
        assert_eq!(status, StatusCode::OK);
    }
    // nobody signed in is told to sign in, and bob is refused, for a plan listed or not
    for plan in [central.clone(), PlanName::new("reef", "nope")?] {
        let request = ax.client.request(Method::DELETE, &paths::plan(&plan));
        is_refused(ax.client.raw(request).await?, "an anonymous removal").await?;
        let response = bob
            .raw(bob.request(Method::DELETE, &paths::plan(&plan)))
            .await?;
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{plan}");
        let error: ApiError = response.json().await?;
        assert_eq!(error.code, ErrorCode::Forbidden);
        assert!(error.message.contains("only an admin"), "{}", error.message);
    }
    let (status, _): (_, serde_json::Value) = ada.get(&paths::plan(&central)).await?;
    assert_eq!(status, StatusCode::OK);
    // ada removes it, and bob keeps his own mode and his overrides for the project and the
    // other plan
    let response = ada
        .raw(ada.request(Method::DELETE, &paths::plan(&central)))
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    let removed: PlanRemoved = response.json().await?;
    assert!(matches!(removed, PlanRemoved::Removed(_)), "{removed:?}");
    let (_, bobs): (_, Preferences) = bob.get(paths::PREFERENCES).await?;
    let scopes: Vec<Scope> = bobs.set.into_iter().map(|kept| kept.scope).collect();
    assert_eq!(scopes, [Scope::Own, project, Scope::plan(&side)]);
    // and the admins' log names her removal
    let (_, log): (_, HistoryPage) = ada.get(paths::USER_HISTORY).await?;
    let newest = log.edits.first().expect("the log keeps the removal");
    assert_eq!(newest.author.describe().as_deref(), Some("ada"));
    assert_eq!(
        newest.edits,
        [Edited::PlanRemoved {
            project: "reef".to_string(),
            plan: "central".to_string(),
            nodes: 0,
        }]
    );
    Ok(())
}

/// A user's own note put is told on the change stream to that user's own streams alone, so the
/// app follows it, while another user's stream never hears of it (C173)
///
/// # Arguments
///
/// * `fx` - The fixture, served asking callers to sign in
pub async fn own_notes_are_told_only_to_their_users_streams<B: Backend + 'static>(
    fx: Fx<B>,
) -> anyhow::Result<()> {
    use reef_api::{NoteEdit, NoteEdited};
    // ada and bob, each signed in, each following the plan's stream
    let ax = fx.api_signing_in().await?;
    first_admin(&ax, "ada").await?;
    let ada = signed_in(&ax, "ada").await?;
    add_by(&ada, "bob", false).await?;
    let bob = signed_in(&ax, "bob").await?;
    let path = paths::changes(Some(&ax.plan.project), Some(&ax.plan.plan));
    let mut adas = ada.open(&path).await?;
    let mut bobs = bob.open(&path).await?;
    assert_eq!(
        (adas.status(), bobs.status()),
        (StatusCode::OK, StatusCode::OK)
    );
    // ada keeps a note of her own
    let put = NoteEdit::Put {
        note: reef_model::NoteSpec {
            name: "my-way".to_string(),
            note_type: "feedback".to_string(),
            description: "Plan in plan mode".to_string(),
            ..reef_model::NoteSpec::default()
        },
        read: None,
    };
    let (status, edited): (_, NoteEdited) = ada.post(paths::MY_NOTES, &put).await?;
    assert_eq!(status, StatusCode::OK, "{edited:?}");
    // which her stream hears of, naming her and the note
    let chunk = tokio::time::timeout(Duration::from_secs(5), adas.chunk()).await??;
    let chunk = chunk.map(|bytes| String::from_utf8_lossy(&bytes).to_string());
    assert!(
        chunk
            .as_deref()
            .is_some_and(|text| text.contains("event: own-notes-changed")
                && text.contains("\"user\":\"ada\"")
                && text.contains("my-way")),
        "{chunk:?}"
    );
    // while bob's hears only the node put after it
    let (status, _): (_, Checked) = ada.post(&paths::nodes(&ax.plan), &work("C2")).await?;
    assert_eq!(status, StatusCode::OK);
    let mut heard = String::new();
    while !heard.contains("C2") {
        let chunk = tokio::time::timeout(Duration::from_secs(5), bobs.chunk()).await??;
        let Some(bytes) = chunk else { break };
        heard.push_str(&String::from_utf8_lossy(&bytes));
    }
    assert!(heard.contains("C2"), "{heard}");
    assert!(!heard.contains("own-notes-changed"), "{heard}");
    assert!(!heard.contains("my-way"), "{heard}");
    Ok(())
}
