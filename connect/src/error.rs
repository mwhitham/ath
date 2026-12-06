//! Errors as fixed sentences.
//!
//! Every message is built from the provider's name, a description this crate
//! wrote (such as "the sleep list"), and a status number. A message never
//! holds a response body, a query string, a key, a token, or a secret, so it
//! is safe to print and to log.

use std::fmt;

/// Why a provider request or sign-in stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// The address is not HTTPS and not on this computer, so nothing was sent.
    Address { what: String },
    /// The provider could not be reached. `kind` is a short fixed phrase.
    Unreachable { provider: &'static str, what: String, kind: &'static str },
    /// The provider answered with an error status.
    Status { provider: &'static str, what: String, status: u16 },
    /// The provider answered with more than the size limit allows.
    TooLarge { provider: &'static str, what: String, limit: u64 },
    /// The provider's answer was not the JSON this crate expects.
    Unreadable { provider: &'static str, what: String },
    /// The provider asked to slow down more often than the back-off allows,
    /// so this provider stops for this run.
    RateLimited { provider: &'static str },
    /// The login no longer works. The athlete signs in again with
    /// `ath connect <provider>`.
    ReconnectNeeded { provider: &'static str, provider_id: &'static str },
    /// A sign-in step failed. The sentence is fixed by this crate.
    SignIn(String),
    /// A downloaded file came from a host that is not the provider's own.
    ForeignHost { provider: &'static str },
    /// The login store could not be read or saved. The sentence is fixed by
    /// the caller's store and holds no secret.
    Store(String),
}

impl ConnectError {
    /// True when the athlete must sign in again.
    pub fn reconnect_needed(&self) -> bool {
        matches!(self, ConnectError::ReconnectNeeded { .. })
    }

    /// True when the provider stops for this run and other providers carry on.
    pub fn stops_provider(&self) -> bool {
        matches!(self, ConnectError::RateLimited { .. } | ConnectError::ReconnectNeeded { .. })
    }

    /// True for a server error: a status of 500 or more.
    pub fn is_server_error(&self) -> bool {
        matches!(self, ConnectError::Status { status, .. } if *status >= 500)
    }
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::Address { what } => {
                write!(f, "refusing to send {what} to an address that is not HTTPS and not this computer")
            }
            ConnectError::Unreachable { provider, what, kind } => {
                write!(f, "could not reach {provider} while reading {what} ({kind})")
            }
            ConnectError::Status { provider, what, status } => {
                write!(f, "{provider} refused the request for {what} (status {status})")
            }
            ConnectError::TooLarge { provider, what, limit } => {
                write!(f, "{provider}'s answer for {what} is larger than {limit} bytes, so it was not read")
            }
            ConnectError::Unreadable { provider, what } => {
                write!(f, "{provider}'s answer for {what} could not be read")
            }
            ConnectError::RateLimited { provider } => write!(
                f,
                "{provider} asked ath to slow down three times, so {provider} stops for this run. Try again later"
            ),
            ConnectError::ReconnectNeeded { provider, provider_id } => {
                write!(f, "the {provider} login no longer works. Sign in again with ath connect {provider_id}")
            }
            ConnectError::SignIn(message) => f.write_str(message),
            ConnectError::ForeignHost { provider } => {
                write!(f, "a file was not downloaded, because it was not on one of {provider}'s own hosts")
            }
            ConnectError::Store(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ConnectError {}
