//! What `media.serve` asks that Audiobookshelf has no equivalent of, and why.

use lemonfiber_contract::capabilities::media::serve;
use lemonfiber_contract::Reasoned;

pub(super) const NO_MEMBERS: &str =
    "Audiobookshelf speaks for none of the household's accounts, so nothing is asked for one";

const NO_DEVICES: &str = "Audiobookshelf opens and ends no device's session for lemonfiber";

const SHOWN_ONCE: &str = "Audiobookshelf shows a key only once, when it is minted";

const NO_OUTSIDE: &str = "Audiobookshelf holds its own accounts, and no outside service holds them";

const NO_KINDS: &str = "Audiobookshelf holds neither films nor series";

const NO_PROXIES: &str = "Audiobookshelf holds no list of addresses trusted to name the client";

const NO_RESTART: &str = "Audiobookshelf cannot be asked to start again";

const NO_GUARD: &str = "Audiobookshelf serves no member through a guard of lemonfiber's";

const NO_TLS: &str = "Audiobookshelf serves no internal TLS port";

const NO_EVENTS: &str = "Audiobookshelf tells nobody what it adds or what goes wrong";

const NO_LIVE_TV: &str = "Audiobookshelf has no live TV";

/// Each operation of `media.serve` this adapter refuses whatever is asked.
pub(crate) const WITHHELD: &[Reasoned] = &[
    Reasoned {
        operation: serve::signed_in::OPERATION,
        why: NO_MEMBERS,
    },
    Reasoned {
        operation: serve::part_way::OPERATION,
        why: NO_MEMBERS,
    },
    Reasoned {
        operation: serve::progressed::OPERATION,
        why: NO_MEMBERS,
    },
    Reasoned {
        operation: serve::sign_out::OPERATION,
        why: NO_DEVICES,
    },
    Reasoned {
        operation: serve::approve_code::OPERATION,
        why: NO_DEVICES,
    },
    Reasoned {
        operation: serve::filed_as::OPERATION,
        why: SHOWN_ONCE,
    },
    Reasoned {
        operation: serve::astray::OPERATION,
        why: SHOWN_ONCE,
    },
    Reasoned {
        operation: serve::account::OPERATION,
        why: NO_OUTSIDE,
    },
    Reasoned {
        operation: serve::listed_as::OPERATION,
        why: NO_OUTSIDE,
    },
    Reasoned {
        operation: serve::series_held::OPERATION,
        why: NO_KINDS,
    },
    Reasoned {
        operation: serve::known_proxies::OPERATION,
        why: NO_PROXIES,
    },
    Reasoned {
        operation: serve::trust_only::OPERATION,
        why: NO_PROXIES,
    },
    Reasoned {
        operation: serve::restart::OPERATION,
        why: NO_RESTART,
    },
    Reasoned {
        operation: serve::declared::OPERATION,
        why: NO_GUARD,
    },
    Reasoned {
        operation: serve::serve_tls::OPERATION,
        why: NO_TLS,
    },
    Reasoned {
        operation: serve::events::OPERATION,
        why: NO_EVENTS,
    },
    Reasoned {
        operation: serve::channels::OPERATION,
        why: NO_LIVE_TV,
    },
    Reasoned {
        operation: serve::guide::OPERATION,
        why: NO_LIVE_TV,
    },
    Reasoned {
        operation: serve::tune::OPERATION,
        why: NO_LIVE_TV,
    },
    Reasoned {
        operation: serve::untune::OPERATION,
        why: NO_LIVE_TV,
    },
];
