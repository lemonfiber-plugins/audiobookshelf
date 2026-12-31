use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use lemonfiber_adapter_kit::credential::Account;
use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Claim, Failure, Owner, Ownership as _};

use super::{an_id, Audiobookshelf};

mod furnishing;
mod keys;
mod screening;
mod serving;

const BASE: &str = "http://audiobookshelf:80";

const USERNAME: &str = "qrstuvwx";

const PASSWORD: &str = "ABCDEFGHIJKLMNOP";

const TOKEN: &str = "the-session-token";

const SIGNED_IN: &str = r#"{"user":{"accessToken":"the-session-token","token":"older"}}"#;

const ROOT: &str = r#"{"id":"u","type":"root"}"#;

const INITIALISED: &str = r#"{"isInit":true,"serverVersion":"2.37.1"}"#;

const UNINITIALISED: &str = r#"{"isInit":false,"serverVersion":"2.37.1"}"#;

const LIBRARIES: &str = r#"{"libraries":[{"id":"491da074-347b-4680-8239-2a230e4cdd9e"},{"id":"not/an-id"},{"id":"591da074-347b-4680-8239-2a230e4cdd9e"}]}"#;

struct Missing;

impl lemonfiber_adapter_kit::credential::AccountHolding for Missing {
    fn account(&self) -> Result<Account, String> {
        Err("upstream.json could not be read: not found".to_owned())
    }
}

/// The minted root, with whichever password was handed over last.
struct HandedOver(Mutex<&'static str>);

impl HandedOver {
    fn password(&self) -> MutexGuard<'_, &'static str> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl lemonfiber_adapter_kit::credential::AccountHolding for HandedOver {
    fn account(&self) -> Result<Account, String> {
        Ok(Account {
            username: USERNAME.to_owned(),
            password: (*self.password()).to_owned(),
        })
    }
}

fn audiobookshelf(fake: &Arc<Fake>) -> Audiobookshelf {
    Audiobookshelf::new(
        fake.clone(),
        BASE,
        Arc::new(Account {
            username: USERNAME.to_owned(),
            password: PASSWORD.to_owned(),
        }),
    )
}

fn signed_in_and(mut routes: Vec<(Method, &'static str, Answer)>) -> Arc<Fake> {
    routes.insert(0, (Method::Post, "/login", Answer::reply(200, SIGNED_IN)));
    Fake::by_route(routes)
}

fn asked(fake: &Fake) -> Vec<(Method, String)> {
    fake.requests()
        .into_iter()
        .map(|one| (one.method, one.url.trim_start_matches(BASE).to_owned()))
        .collect()
}

fn body_of(fake: &Fake, path: &str) -> Option<serde_json::Value> {
    fake.requests()
        .into_iter()
        .find(|one| one.url.ends_with(path) && one.body.is_some())
        .and_then(|one| one.body)
        .and_then(|body| serde_json::from_str(&body).ok())
}

fn header_of(fake: &Fake, path: &str, name: &str) -> Option<String> {
    fake.requests()
        .into_iter()
        .find(|one| one.url.contains(path))
        .and_then(|one| {
            one.headers
                .into_iter()
                .find(|(held, _)| held == name)
                .map(|(_, value)| value)
        })
}

fn refused_saying(outcome: Result<impl std::fmt::Debug, Failure>, said: &str) -> bool {
    matches!(outcome, Err(Failure::Refused { detail, .. }) if detail.contains(said))
}

fn unsupported(outcome: Result<impl std::fmt::Debug, Failure>) -> bool {
    matches!(outcome, Err(Failure::Unsupported { service, .. }) if service == "audiobookshelf")
}

#[tokio::test]
async fn it_answers_while_its_health_check_succeeds() {
    let up = Fake::always(Answer::reply(200, r#"{"success":true}"#));
    assert!(audiobookshelf(&up).answers().await);
    assert_eq!(asked(&up), [(Method::Get, "/healthcheck".to_owned())]);
    for down in [Fake::silent(), Fake::always(Answer::reply(500, ""))] {
        assert!(!audiobookshelf(&down).answers().await);
    }
}

#[tokio::test]
async fn one_session_is_opened_as_the_root_and_carried_on_every_read_after() {
    let fake = signed_in_and(vec![(
        Method::Get,
        "/api/libraries",
        Answer::reply(200, r#"{"libraries":[]}"#),
    )]);
    let audiobookshelf = audiobookshelf(&fake);
    assert!(audiobookshelf.libraries().await.is_ok());
    assert!(audiobookshelf.libraries().await.is_ok());
    assert_eq!(
        asked(&fake),
        [
            (Method::Post, "/login".to_owned()),
            (Method::Get, "/api/libraries".to_owned()),
            (Method::Get, "/api/libraries".to_owned()),
        ]
    );
    assert_eq!(
        body_of(&fake, "/login"),
        Some(serde_json::json!({ "username": USERNAME, "password": PASSWORD }))
    );
    assert_eq!(
        header_of(&fake, "/login", "x-return-tokens").as_deref(),
        Some("true")
    );
    assert_eq!(
        header_of(&fake, "/login", "Content-Type").as_deref(),
        Some("application/json")
    );
    assert!(fake
        .requests()
        .iter()
        .filter(|one| one.url.contains("/api/"))
        .all(|one| one
            .headers
            .contains(&("Authorization".to_owned(), format!("Bearer {TOKEN}")))));
}

#[tokio::test]
async fn a_session_audiobookshelf_refuses_is_opened_again_once() {
    let fake = Fake::by_route_in_turn(vec![
        (Method::Post, "/login", vec![Answer::reply(200, SIGNED_IN)]),
        (
            Method::Get,
            "/api/libraries",
            vec![
                Answer::reply(401, "Unauthorized"),
                Answer::reply(200, r#"{"libraries":[]}"#),
            ],
        ),
    ]);
    assert_eq!(
        audiobookshelf(&fake).libraries().await.ok(),
        Some(Vec::new())
    );
    assert_eq!(
        asked(&fake),
        [
            (Method::Post, "/login".to_owned()),
            (Method::Get, "/api/libraries".to_owned()),
            (Method::Post, "/login".to_owned()),
            (Method::Get, "/api/libraries".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_session_answers_for_no_account_but_the_one_it_was_opened_for() {
    let fake = Fake::by_route_in_turn(vec![
        (
            Method::Post,
            "/login",
            vec![
                Answer::reply(200, SIGNED_IN),
                Answer::reply(401, "Unauthorized"),
            ],
        ),
        (
            Method::Get,
            "/api/libraries",
            vec![Answer::reply(200, r#"{"libraries":[]}"#)],
        ),
        (
            Method::Get,
            "/status",
            vec![Answer::reply(200, INITIALISED)],
        ),
    ]);
    let held = Arc::new(HandedOver(Mutex::new(PASSWORD)));
    let audiobookshelf = Audiobookshelf::new(fake.clone(), BASE, held.clone());
    assert!(audiobookshelf.libraries().await.is_ok());
    *held.password() = "a-wrong-password";
    assert!(matches!(
        audiobookshelf.libraries().await,
        Err(Failure::Unauthorised { .. })
    ));
    assert_eq!(audiobookshelf.owner().await.ok(), Some(Owner::Theirs));
}

#[tokio::test]
async fn it_is_theirs_once_its_password_was_changed_whatever_the_session_held_still_opens() {
    let fake = Fake::by_route_in_turn(vec![
        (
            Method::Get,
            "/status",
            vec![Answer::reply(200, INITIALISED)],
        ),
        (
            Method::Post,
            "/login",
            vec![
                Answer::reply(200, SIGNED_IN),
                Answer::reply(401, "Unauthorized"),
            ],
        ),
        (Method::Get, "/api/me", vec![Answer::reply(200, ROOT)]),
    ]);
    let audiobookshelf = audiobookshelf(&fake);
    assert_eq!(audiobookshelf.owner().await.ok(), Some(Owner::Ours));
    assert_eq!(audiobookshelf.owner().await.ok(), Some(Owner::Theirs));
}

#[tokio::test]
async fn an_account_audiobookshelf_refused_is_presented_again_only_once_it_was_away() {
    let fake = Fake::by_route_in_turn(vec![
        (
            Method::Post,
            "/login",
            vec![
                Answer::reply(401, "Unauthorized"),
                Answer::reply(200, SIGNED_IN),
            ],
        ),
        (
            Method::Get,
            "/healthcheck",
            vec![Answer::unreached("starting again")],
        ),
        (
            Method::Get,
            "/api/libraries",
            vec![Answer::reply(200, r#"{"libraries":[]}"#)],
        ),
    ]);
    let audiobookshelf = audiobookshelf(&fake);
    assert!(matches!(
        audiobookshelf.libraries().await,
        Err(Failure::Unauthorised { .. })
    ));
    assert!(matches!(
        audiobookshelf.libraries().await,
        Err(Failure::Remembered { .. })
    ));
    assert_eq!(asked(&fake), [(Method::Post, "/login".to_owned())]);
    assert!(!audiobookshelf.answers().await);
    assert!(audiobookshelf.libraries().await.is_ok());
}

#[tokio::test]
async fn an_audiobookshelf_that_lets_nobody_sign_in_for_now_is_unavailable_and_left_alone() {
    let fake = Fake::by_route(vec![(Method::Post, "/login", Answer::reply(429, ""))]);
    let audiobookshelf = audiobookshelf(&fake);
    for _ in 0..2 {
        assert!(matches!(
            audiobookshelf.libraries().await,
            Err(Failure::Unavailable { .. })
        ));
    }
    assert_eq!(asked(&fake), [(Method::Post, "/login".to_owned())]);
}

#[tokio::test]
async fn a_session_with_no_token_is_refused() {
    let fake = Fake::always(Answer::reply(200, r#"{"user":{"accessToken":""}}"#));
    assert!(refused_saying(
        audiobookshelf(&fake).libraries().await,
        "no token"
    ));
}

#[tokio::test]
async fn a_root_it_does_not_hold_is_refused_before_anything_is_asked() {
    let fake = Fake::silent();
    let audiobookshelf = Audiobookshelf::new(fake.clone(), BASE, Arc::new(Missing));
    assert!(refused_saying(
        audiobookshelf.libraries().await,
        "the root account lemonfiber keeps for Audiobookshelf in upstream.json"
    ));
    assert!(fake.requests().is_empty());
}

#[tokio::test]
async fn the_libraries_are_the_ones_spelled_as_its_identifiers_are() {
    let fake = signed_in_and(vec![(
        Method::Get,
        "/api/libraries",
        Answer::reply(200, LIBRARIES),
    )]);
    assert_eq!(
        audiobookshelf(&fake).libraries().await.ok(),
        Some(vec![
            "491da074-347b-4680-8239-2a230e4cdd9e".to_owned(),
            "591da074-347b-4680-8239-2a230e4cdd9e".to_owned(),
        ])
    );
}

#[test]
fn an_identifier_is_thirty_two_hexadecimal_marks_with_or_without_hyphens() {
    assert!(an_id("c747698d-e2f9-41b8-8770-35e2e2c5fd1a"));
    assert!(an_id("00000000000000000000000000000000"));
    assert!(!an_id("c747698d"));
    assert!(!an_id("c747698d-e2f9-41b8-8770-35e2e2c5fd1a-0"));
    assert!(!an_id("../../api/me/../../../../../../../"));
}

#[tokio::test]
async fn nobody_holds_it_while_its_first_run_has_not_made_a_root() {
    let fake = Fake::by_route(vec![(
        Method::Get,
        "/status",
        Answer::reply(200, UNINITIALISED),
    )]);
    assert_eq!(audiobookshelf(&fake).owner().await.ok(), Some(Owner::Open));
    assert_eq!(asked(&fake), [(Method::Get, "/status".to_owned())]);
}

#[tokio::test]
async fn it_is_ours_where_the_minted_root_signs_in() {
    let fake = signed_in_and(vec![
        (Method::Get, "/status", Answer::reply(200, INITIALISED)),
        (Method::Get, "/api/me", Answer::reply(200, ROOT)),
    ]);
    assert_eq!(audiobookshelf(&fake).owner().await.ok(), Some(Owner::Ours));
    assert_eq!(
        asked(&fake),
        [
            (Method::Get, "/status".to_owned()),
            (Method::Post, "/login".to_owned()),
            (Method::Get, "/api/me".to_owned()),
        ]
    );
}

#[tokio::test]
async fn it_is_theirs_where_the_minted_root_is_refused() {
    for (login, me) in [
        (Answer::reply(401, "Unauthorized"), Answer::reply(200, ROOT)),
        (
            Answer::reply(200, SIGNED_IN),
            Answer::reply(403, "Forbidden"),
        ),
    ] {
        let fake = Fake::by_route(vec![
            (Method::Get, "/status", Answer::reply(200, INITIALISED)),
            (Method::Post, "/login", login),
            (Method::Get, "/api/me", me),
        ]);
        assert_eq!(
            audiobookshelf(&fake).owner().await.ok(),
            Some(Owner::Theirs)
        );
    }
}

#[tokio::test]
async fn an_owner_it_cannot_read_is_refused() {
    let unreadable = Fake::always(Answer::reply(200, "<html>"));
    assert!(refused_saying(
        audiobookshelf(&unreadable).owner().await,
        "root account could not be read"
    ));
    let failing = signed_in_and(vec![
        (Method::Get, "/status", Answer::reply(200, INITIALISED)),
        (Method::Get, "/api/me", Answer::reply(500, "")),
    ]);
    assert!(refused_saying(
        audiobookshelf(&failing).owner().await,
        "HTTP 500"
    ));
}

#[tokio::test]
async fn a_claim_makes_the_minted_root_while_nobody_holds_it() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/status", Answer::reply(200, UNINITIALISED)),
        (Method::Post, "/init", Answer::reply(200, "OK")),
    ]);
    assert_eq!(
        audiobookshelf(&fake).claim().await.ok(),
        Some(Claim::Held(Owner::Ours))
    );
    assert_eq!(
        asked(&fake),
        [
            (Method::Get, "/status".to_owned()),
            (Method::Post, "/init".to_owned()),
        ]
    );
    assert_eq!(
        body_of(&fake, "/init"),
        Some(serde_json::json!({
            "newRoot": { "username": USERNAME, "password": PASSWORD }
        }))
    );
}

#[tokio::test]
async fn a_claim_changes_nothing_somebody_already_holds() {
    let fake = signed_in_and(vec![
        (Method::Get, "/status", Answer::reply(200, INITIALISED)),
        (Method::Get, "/api/me", Answer::reply(200, ROOT)),
    ]);
    assert_eq!(
        audiobookshelf(&fake).claim().await.ok(),
        Some(Claim::Held(Owner::Ours))
    );
    assert!(!fake.asked_for("/init"));
}

#[tokio::test]
async fn a_claim_another_first_run_beat_answers_who_holds_it_now() {
    let fake = Fake::by_route_in_turn(vec![
        (
            Method::Get,
            "/status",
            vec![
                Answer::reply(200, UNINITIALISED),
                Answer::reply(200, INITIALISED),
            ],
        ),
        (Method::Post, "/init", vec![Answer::reply(500, "")]),
        (
            Method::Post,
            "/login",
            vec![Answer::reply(401, "Unauthorized")],
        ),
    ]);
    assert_eq!(
        audiobookshelf(&fake).claim().await.ok(),
        Some(Claim::Held(Owner::Theirs))
    );
}

#[tokio::test]
async fn a_claim_refused_while_nobody_holds_it_is_a_refusal() {
    let fake = Fake::by_route(vec![
        (Method::Get, "/status", Answer::reply(200, UNINITIALISED)),
        (Method::Post, "/init", Answer::reply(500, "")),
    ]);
    assert!(refused_saying(
        audiobookshelf(&fake).claim().await,
        "HTTP 500"
    ));
}

#[tokio::test]
async fn only_an_account_that_administers_it_is_ours() {
    for (kind, owner) in [
        ("root", Owner::Ours),
        ("admin", Owner::Ours),
        ("user", Owner::Theirs),
        ("guest", Owner::Theirs),
    ] {
        let fake = signed_in_and(vec![
            (Method::Get, "/status", Answer::reply(200, INITIALISED)),
            (
                Method::Get,
                "/api/me",
                Answer::reply(200, format!(r#"{{"id":"u","type":"{kind}"}}"#)),
            ),
        ]);
        assert_eq!(
            audiobookshelf(&fake).owner().await.ok(),
            Some(owner),
            "{kind}"
        );
    }
    let untold = signed_in_and(vec![
        (Method::Get, "/status", Answer::reply(200, INITIALISED)),
        (Method::Get, "/api/me", Answer::reply(200, r#"{"id":"u"}"#)),
    ]);
    assert!(refused_saying(
        audiobookshelf(&untold).owner().await,
        "signed in could not be read"
    ));
}

#[tokio::test]
async fn no_refusal_repeats_the_account_audiobookshelf_said_back() {
    let echo = format!("no such account {USERNAME} with {PASSWORD}");
    let signing = Fake::by_route(vec![
        (Method::Get, "/status", Answer::reply(200, INITIALISED)),
        (Method::Post, "/login", Answer::reply(400, &echo)),
    ]);
    let claiming = Fake::by_route(vec![
        (Method::Get, "/status", Answer::reply(200, UNINITIALISED)),
        (Method::Post, "/init", Answer::reply(400, &echo)),
    ]);
    for said in [
        format!("{:?}", audiobookshelf(&signing).owner().await),
        format!("{:?}", audiobookshelf(&claiming).claim().await),
    ] {
        assert!(said.contains("HTTP 400"), "{said}");
        assert!(!said.contains(USERNAME) && !said.contains(PASSWORD));
    }
}

/// Each account as the core hands it over: written into a directory's `upstream.json` and
/// read back from there. A name with a space and quotes, and an email address, each with a
/// password holding a space, quotes and letters outside ASCII.
fn handed_over() -> Vec<(Account, lemonfiber_adapter_kit::credential::UpstreamAccount)> {
    use lemonfiber_contract::adapter::{UPSTREAM_FILE, UPSTREAM_PASSWORD, UPSTREAM_USERNAME};
    [r#"Jane "J" Doe"#, "jane.doe@example.org"]
        .iter()
        .enumerate()
        .map(|(at, name)| {
            let account = Account {
                username: (*name).to_owned(),
                password: r#"pä "ss":w/ørd '&=+!"#.to_owned(),
            };
            let directory = std::env::temp_dir().join(format!(
                "audiobookshelf-adapter-{}-{at}",
                std::process::id()
            ));
            assert!(std::fs::create_dir_all(&directory).is_ok());
            let written = serde_json::json!({
                UPSTREAM_USERNAME: account.username,
                UPSTREAM_PASSWORD: account.password,
            });
            assert!(std::fs::write(directory.join(UPSTREAM_FILE), written.to_string()).is_ok());
            let held =
                lemonfiber_adapter_kit::credential::UpstreamAccount::in_directory(&directory);
            (account, held)
        })
        .collect()
}

#[tokio::test]
async fn an_account_is_presented_as_it_is_spelled() {
    for (account, held) in handed_over() {
        let fake = signed_in_and(vec![(
            Method::Get,
            "/api/libraries",
            Answer::reply(200, r#"{"libraries":[]}"#),
        )]);
        let theirs = Audiobookshelf::new(fake.clone(), BASE, Arc::new(held));
        assert!(theirs.libraries().await.is_ok());
        assert_eq!(
            body_of(&fake, "/login"),
            Some(serde_json::json!({
                "username": account.username,
                "password": account.password,
            }))
        );
    }
}

#[tokio::test]
async fn a_session_it_cannot_read_is_refused() {
    let fake = Fake::always(Answer::reply(200, "<html>"));
    assert!(refused_saying(
        audiobookshelf(&fake).libraries().await,
        "opened could not be read"
    ));
}
