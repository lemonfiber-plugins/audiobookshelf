//! What this adapter says it is, and the kit that serves its contracts.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::{media, owner};
use lemonfiber_contract::Spoken;

use crate::audiobookshelf::{owning, withholding, Audiobookshelf};

/// Where Audiobookshelf answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://audiobookshelf:80";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "Audiobookshelf";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// The minor of `owner.claim` this adapter knows every operation and field up to.
const OWNER_CLAIM_MINOR: u32 = 2;

/// The minor of `media.serve` this adapter knows every operation and field up to.
const MEDIA_SERVE_MINOR: u32 = 10;

/// Each contract this adapter speaks, without the operations it refuses whatever is asked.
const SPEAKS: &[Spoken] = &[
    owner::claim::speaking(OWNER_CLAIM_MINOR).without(owning::WITHHELD),
    media::serve::speaking(MEDIA_SERVE_MINOR).without(withholding::WITHHELD),
];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contracts, served from `audiobookshelf` under `key`, ready while Audiobookshelf
/// answers.
#[must_use]
pub fn kit(key: String, audiobookshelf: Arc<Audiobookshelf>) -> Kit {
    let asked = Arc::clone(&audiobookshelf);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(owner::claim::served(Arc::clone(&audiobookshelf)))
        .serving(media::serve::served(audiobookshelf))
}

#[cfg(test)]
mod tests;
