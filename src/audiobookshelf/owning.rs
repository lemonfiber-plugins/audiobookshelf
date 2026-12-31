//! Who holds Audiobookshelf's root account, and claiming it: the root lemonfiber minted,
//! made by Audiobookshelf's first-run setup while nobody has made one.

use async_trait::async_trait;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{Claim, Failure, Owner, Ownership, Unheld};
use serde::Deserialize;

use super::{Audiobookshelf, ME};

const STATUS: &str = "/status";

const INIT: &str = "/init";

/// The kinds of account that administer Audiobookshelf.
const ADMINISTRATORS: [&str; 2] = ["root", "admin"];

const CLAIMED_ITSELF: &str =
    "Audiobookshelf is claimed with the root account lemonfiber minted for this plugin, which no outside service holds";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    is_init: bool,
}

/// The account a session is held by, as Audiobookshelf describes it.
#[derive(Deserialize)]
struct Account {
    #[serde(rename = "type")]
    kind: String,
}

impl Audiobookshelf {
    async fn initialised(&self) -> Result<bool, Failure> {
        let response = self
            .endpoint
            .send(&self.request(Method::Get, STATUS, None, None))
            .await?;
        let status: Status = self.endpoint.decode(
            &response,
            "whether Audiobookshelf has its root account could not be read",
        )?;
        Ok(status.is_init)
    }
}

#[async_trait]
impl Ownership for Audiobookshelf {
    async fn owner(&self) -> Result<Owner, Failure> {
        if !self.initialised().await? {
            return Ok(Owner::Open);
        }
        let account = self
            .read::<Account>(ME, "the account Audiobookshelf signed in could not be read")
            .await;
        match account {
            Ok(account) if ADMINISTRATORS.contains(&account.kind.as_str()) => Ok(Owner::Ours),
            Ok(_) | Err(Failure::Unauthorised { .. }) => Ok(Owner::Theirs),
            Err(failure) => Err(failure),
        }
    }

    async fn claim(&self) -> Result<Claim, Failure> {
        let held = self.owner().await?;
        if held != Owner::Open {
            return Ok(Claim::Held(held));
        }
        let root = serde_json::json!({ "newRoot": self.root()? }).to_string();
        let response = self
            .endpoint
            .send(&self.request(Method::Post, INIT, Some(root), None))
            .await?;
        if response.is_success() {
            return Ok(Claim::Held(Owner::Ours));
        }
        match self.owner().await? {
            Owner::Open => Err(self.unsaid(&response)),
            held => Ok(Claim::Held(held)),
        }
    }

    async fn claimed_by(&self) -> Result<Option<String>, Failure> {
        Err(Self::unsupported(CLAIMED_ITSELF))
    }

    async fn opt_out(&self) -> Result<Vec<Unheld>, Failure> {
        Err(Self::unsupported(CLAIMED_ITSELF))
    }
}
