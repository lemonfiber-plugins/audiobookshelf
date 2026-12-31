//! Audiobookshelf, the audiobook server, asked through its own API as the root account
//! lemonfiber minted for this adapter.

use std::sync::Arc;
use std::time::Duration;

use lemonfiber_adapter_kit::credential::{Account, AccountHolding};
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_adapter_kit::guarding::own;
use lemonfiber_adapter_kit::presented;
use lemonfiber_adapter_kit::signing::{CountedBy, Held, Judged, Limits, Session, Signing};
use lemonfiber_ports::http::{Fetched, Http, Method, Request, Response, JSON};
use lemonfiber_ports::service::Failure;
use serde::Deserialize;

mod furnishing;
mod keys;
pub(crate) mod owning;
mod screening;
mod serving;
pub(crate) mod withholding;

/// What every failure is blamed on.
pub const SERVICE: &str = "audiobookshelf";

const HEALTH: &str = "/healthcheck";

const LOGIN: &str = "/login";

const LIBRARIES: &str = "/api/libraries";

const ME: &str = "/api/me";

const ITEMS: &str = "/api/items";

const RETURN_TOKENS: &str = "x-return-tokens";

const AUTHORIZATION: &str = "Authorization";

const CONTENT_TYPE: &str = "Content-Type";

const SESSION_REFUSED: u16 = 401;

const ABSENT: u16 = 404;

const TOO_OFTEN: u16 = 429;

const NO_ROOT: &str =
    "this adapter could not read the root account lemonfiber keeps for Audiobookshelf in upstream.json";

/// How often Audiobookshelf is signed in to wrongly at most. It counts the wrong sign-ins of
/// everybody together, whatever the account, and at forty in ten minutes nobody signs in with a
/// password until those are over: most of them are left to the household.
const LIMITS: Limits = Limits {
    shuts_out_at: 10,
    counted_by: CountedBy::WhoeverAsks,
    counts_for: Some(Duration::from_secs(10 * 60)),
    forgets_once_taken: false,
    at_once: 3,
    shut_for: Duration::from_secs(10 * 60),
    rates: &[],
};

/// A client for one Audiobookshelf, signed in as the root account `account`
/// supplies, holding the session it opened until Audiobookshelf refuses it.
pub struct Audiobookshelf {
    http: Arc<dyn Http>,
    endpoint: Endpoint,
    account: Arc<dyn AccountHolding>,
    signing: Signing,
    session: Session<String>,
}

#[derive(Deserialize)]
struct Login {
    user: SignedIn,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignedIn {
    access_token: String,
}

#[derive(Deserialize)]
struct Libraries {
    libraries: Vec<LibraryHeld>,
}

#[derive(Deserialize)]
struct LibraryHeld {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    folders: Vec<FolderRead>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FolderRead {
    full_path: String,
}

impl Audiobookshelf {
    /// The Audiobookshelf reached at `base` over `http`, signed in as the root account
    /// `account` supplies.
    #[must_use]
    pub fn new(
        http: Arc<dyn Http>,
        base: impl Into<String>,
        account: Arc<dyn AccountHolding>,
    ) -> Self {
        Self {
            endpoint: Endpoint::new(Arc::clone(&http), base, SERVICE),
            http,
            account,
            signing: Signing::new(LIMITS),
            session: Session::default(),
        }
    }

    /// Whether Audiobookshelf says it is healthy, which it says to anybody. Where it does not answer,
    /// it may have been started again since, and an account it refused is presented to it once more.
    pub async fn answers(&self) -> bool {
        let answer = self
            .endpoint
            .send(&self.request(Method::Get, HEALTH, None, None))
            .await;
        if answer.is_err() {
            self.signing.away();
        }
        answer.is_ok_and(|response| response.is_success())
    }

    fn root(&self) -> Result<Account, Failure> {
        self.account
            .account()
            .map_err(|_| self.endpoint.refused_itself(NO_ROOT))
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
        bearer: Option<&str>,
    ) -> Request {
        let mut headers = Vec::new();
        if let Some(token) = bearer {
            headers.push((AUTHORIZATION.to_owned(), format!("Bearer {token}")));
        }
        if body.is_some() {
            headers.push((CONTENT_TYPE.to_owned(), JSON.to_owned()));
        }
        Request {
            method,
            url: self.endpoint.url(path),
            headers,
            body,
            pinned: None,
            deadline: None,
        }
    }

    /// The token of the session `account` opens.
    async fn login(&self, account: &Account) -> Result<String, Failure> {
        let mut asking = self.request(
            Method::Post,
            LOGIN,
            Some(spelled(account).to_string()),
            None,
        );
        asking
            .headers
            .push((RETURN_TOKENS.to_owned(), "true".to_owned()));
        let answer = self
            .signing
            .presenting(&presenting(account), self.endpoint.hand(&asking), judged)
            .await
            .map_err(|held| self.endpoint.held(held))?;
        if judged(&answer) == Judged::Shut {
            return Err(self.endpoint.held(Held::Shut));
        }
        let login: Login = self.endpoint.decode(
            &answer?,
            "the session Audiobookshelf opened could not be read",
        )?;
        if login.user.access_token.is_empty() {
            return Err(self
                .endpoint
                .refused_itself("Audiobookshelf opened a session with no token"));
        }
        Ok(login.user.access_token)
    }

    /// The session held for the root account held now, or a new one where that is `stale` or there
    /// is none.
    async fn session(&self, stale: Option<&String>) -> Result<String, Failure> {
        let account = self.root()?;
        self.session
            .open(&presenting(&account), stale, self.login(&account))
            .await
    }

    async fn as_root(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<Response, Failure> {
        let token = self.session(None).await?;
        let response = self
            .endpoint
            .send(&self.request(method, path, body.clone(), Some(&token)))
            .await?;
        if response.status != SESSION_REFUSED {
            return Ok(response);
        }
        let token = self.session(Some(&token)).await?;
        self.endpoint
            .send(&self.request(method, path, body, Some(&token)))
            .await
    }

    async fn fetched_as_root(&self, path: &str, most: usize) -> Result<Fetched, Failure> {
        let token = self.session(None).await?;
        let fetched = self.fetched(path, &token, most).await?;
        if fetched.status != SESSION_REFUSED {
            return Ok(fetched);
        }
        let token = self.session(Some(&token)).await?;
        self.fetched(path, &token, most).await
    }

    async fn fetched(&self, path: &str, token: &str, most: usize) -> Result<Fetched, Failure> {
        presented(token);
        self.http
            .fetch(&self.request(Method::Get, path, None, Some(token)), most)
            .await
            .map_err(|_| Failure::Unavailable {
                service: SERVICE.to_owned(),
            })
    }

    async fn read<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        what: &str,
    ) -> Result<T, Failure> {
        let response = self.as_root(Method::Get, path, None).await?;
        self.endpoint.decode(&response, what)
    }

    async fn done(&self, method: Method, path: &str, body: Option<String>) -> Result<(), Failure> {
        let response = self.as_root(method, path, body).await?;
        self.endpoint.expect_success(&response)
    }

    async fn shelved(&self) -> Result<Libraries, Failure> {
        self.read(
            LIBRARIES,
            "the libraries Audiobookshelf holds could not be read",
        )
        .await
    }

    async fn libraries(&self) -> Result<Vec<String>, Failure> {
        Ok(self
            .shelved()
            .await?
            .libraries
            .into_iter()
            .map(|library| library.id)
            .filter(|id| an_id(id))
            .collect())
    }

    fn unsupported(why: &'static str) -> Failure {
        Failure::Unsupported {
            service: SERVICE.to_owned(),
            detail: own(why),
            behind: None,
        }
    }
}

fn presenting(account: &Account) -> [&str; 2] {
    [&account.username, &account.password]
}

/// `account`, as Audiobookshelf takes one.
fn spelled(account: &Account) -> serde_json::Value {
    serde_json::json!({ "username": account.username, "password": account.password })
}

/// What the answer to a sign-in says of the account.
fn judged(answer: &Result<Response, Failure>) -> Judged {
    match answer {
        Err(_) => Judged::Away,
        Ok(response) if response.is_success() => Judged::Taken,
        Ok(response) if response.status == SESSION_REFUSED => Judged::Refused,
        Ok(response) if response.status == TOO_OFTEN => Judged::Shut,
        Ok(_) => Judged::Nothing,
    }
}

/// Whether `id` is spelled as the identifiers Audiobookshelf assigns are.
fn an_id(id: &str) -> bool {
    (32..=36).contains(&id.len())
        && id
            .bytes()
            .all(|mark| mark.is_ascii_hexdigit() || mark == b'-')
}

#[cfg(test)]
mod tests;
