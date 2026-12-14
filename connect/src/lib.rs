//! Athletic Standard provider connections (D352–D357).
//!
//! This crate reads each provider's own API with the athlete's own
//! credentials. It holds no file or database code, so `ath` on a computer,
//! the phone library, and a sync service can share one copy. The caller
//! keeps the login (the password store on a computer) and turns the pages
//! this crate fetches into records.
//!
//! - `providers`: the provider table. Each row has the provider's addresses,
//!   sign-in kind, scopes, the data it reads, window sizes, history limits,
//!   rate budget, and its row in the sync table (D353).
//! - `sync_table`: `docs/reference/providers/sync.mdx` and the text
//!   `ath connect list` prints, both from the provider table.
//! - `http`: the HTTP rules. Size and time limits, no redirects, HTTPS only
//!   except to this computer, fixed error sentences, and credential-shaped
//!   values withheld from responses.
//! - `pace`: pacing to each provider's budget, `Retry-After`, and the 15, 30,
//!   and 60 second back-off.
//! - `login` and `oauth`: what is saved for a provider, the token rules, and
//!   OAuth 2 sign-in with the athlete's own client ID and secret.
//! - `garmin_key`: the exchange of a Garmin Personal API key for a token.
//! - `window` and `history`: the date windows a pull reads, and where a pull
//!   starts.
//! - `session` and `fetch`: one provider's requests for one run, and the
//!   pages each provider's data arrives in.

pub mod error;
pub mod fetch;
pub mod garmin_key;
pub mod history;
pub mod http;
pub mod login;
pub mod oauth;
pub mod pace;
pub mod providers;
pub mod session;
pub mod sync_table;
pub mod window;

pub use error::ConnectError;
pub use fetch::{DownloadedFile, Page};
pub use providers::{Connection, DataKind, ProviderId};

/// A result whose error is a fixed sentence that never holds a secret.
pub type Result<T> = std::result::Result<T, ConnectError>;
