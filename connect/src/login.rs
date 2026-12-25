//! What is saved for one provider, and the token rules (spec 3.2.0 section 6.2).
//!
//! - A token is refreshed 5 minutes before it expires.
//! - When a refresh answer has no refresh token, the old one is kept.
//! - A rotated refresh token is saved before anything else happens, because
//!   WHOOP and Withings refuse the old one from then on.
//! - On a 401 from a data call the token is refreshed once and the call is
//!   tried once more (`session`).
//! - A 400 or 401 on refresh, or a full day of only 401 or 403 answers, means
//!   the athlete must sign in again.
//! - One lock is held around a refresh, so two runs never refresh at once.
//!
//! The caller keeps the login. On a computer, `ath` saves it in the password
//! store (D75, D357).

use std::cell::RefCell;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::providers::ProviderId;

/// Seconds before expiry when a token is refreshed.
pub const REFRESH_MARGIN_SECONDS: i64 = 5 * 60;

/// Seconds of only 401 or 403 answers after which the login is treated as
/// cancelled.
pub const DENIED_FOR_SECONDS: i64 = 24 * 60 * 60;

/// Everything saved for one provider. It holds secrets, so it lives only in
/// the password store and is never printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Login {
    /// One sign-in, unchanged by refresh. Older saved logins may lack it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_id: Option<String>,
    /// Garmin's Personal API key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    /// When the access token expires, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    /// The provider's ID for the athlete, where sign-in gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// The redirect address the athlete registered, for a paste-back provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    /// When sign-in finished, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connected_at: Option<i64>,
    /// When the provider began answering only 401 or 403, in seconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denied_since: Option<i64>,
    /// The athlete must sign in again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reconnect_needed: bool,
}

/// A token answer from the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenAnswer {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Seconds the access token lasts.
    pub expires_in: Option<i64>,
    /// The provider's ID for the athlete: Polar's `x_user_id`, Withings' `userid`.
    pub user_id: Option<String>,
}

impl Login {
    /// True when the access token expires within the refresh margin.
    pub fn needs_refresh(&self, now: i64) -> bool {
        self.access_token.is_none() || self.expires_at.is_some_and(|at| now >= at - REFRESH_MARGIN_SECONDS)
    }

    /// Take a token answer. The old refresh token stays when none came back.
    pub fn absorb(&mut self, answer: TokenAnswer, now: i64) {
        self.access_token = Some(answer.access_token);
        if let Some(refresh) = answer.refresh_token.filter(|token| !token.is_empty()) {
            self.refresh_token = Some(refresh);
        }
        self.expires_at = answer.expires_in.map(|seconds| now + seconds);
        if answer.user_id.is_some() {
            self.user_id = answer.user_id;
        }
        self.reconnect_needed = false;
        self.denied_since = None;
    }

    /// Note a 401 or 403 answer. Returns true when the provider has refused
    /// every call for a full day, so the athlete must sign in again.
    pub fn note_denied(&mut self, now: i64) -> bool {
        let since = *self.denied_since.get_or_insert(now);
        if now - since >= DENIED_FOR_SECONDS {
            self.reconnect_needed = true;
        }
        self.reconnect_needed
    }

    /// Note an answer the provider accepted.
    pub fn note_accepted(&mut self) -> bool {
        let changed = self.denied_since.is_some();
        self.denied_since = None;
        changed
    }

    /// Every secret this login holds, for checks that nothing printed holds one.
    pub fn secrets(&self) -> Vec<&str> {
        [&self.api_key, &self.client_secret, &self.access_token, &self.refresh_token]
            .into_iter()
            .filter_map(|value| value.as_deref())
            .filter(|value| !value.is_empty())
            .collect()
    }

    /// True when the login can be used to read data.
    pub fn is_signed_in(&self) -> bool {
        self.api_key.is_some() || self.access_token.is_some()
    }
}

/// Where logins are kept, and the refresh lock.
pub trait LoginStore {
    /// The saved login for a provider.
    fn load(&self, provider: ProviderId) -> Option<Login>;
    /// Save a login. The message of an error holds no secret.
    fn save(&self, provider: ProviderId, login: &Login) -> Result<(), String>;
    /// Hold the refresh lock for a provider until the returned guard drops.
    fn lock(&self, provider: ProviderId) -> Result<Box<dyn std::any::Any>, String>;
}

/// Logins in memory, for tests and for a caller that keeps them elsewhere.
#[derive(Debug, Default)]
pub struct MemoryLoginStore {
    logins: RefCell<HashMap<ProviderId, Login>>,
    saves: RefCell<Vec<ProviderId>>,
}

impl MemoryLoginStore {
    pub fn new() -> Self {
        MemoryLoginStore::default()
    }

    pub fn with(provider: ProviderId, login: Login) -> Self {
        let store = MemoryLoginStore::default();
        store.logins.borrow_mut().insert(provider, login);
        store
    }

    /// How many times a login was saved.
    pub fn save_count(&self) -> usize {
        self.saves.borrow().len()
    }
}

impl LoginStore for MemoryLoginStore {
    fn load(&self, provider: ProviderId) -> Option<Login> {
        self.logins.borrow().get(&provider).cloned()
    }

    fn save(&self, provider: ProviderId, login: &Login) -> Result<(), String> {
        self.logins.borrow_mut().insert(provider, login.clone());
        self.saves.borrow_mut().push(provider);
        Ok(())
    }

    fn lock(&self, _: ProviderId) -> Result<Box<dyn std::any::Any>, String> {
        Ok(Box::new(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(refresh: Option<&str>) -> TokenAnswer {
        TokenAnswer {
            access_token: "access-2".into(),
            refresh_token: refresh.map(str::to_string),
            expires_in: Some(3600),
            user_id: None,
        }
    }

    #[test]
    fn a_token_is_refreshed_five_minutes_early() {
        let login = Login { access_token: Some("a".into()), expires_at: Some(10_000), ..Login::default() };
        assert!(!login.needs_refresh(10_000 - 301));
        assert!(login.needs_refresh(10_000 - 300));
        assert!(Login::default().needs_refresh(0));
        let lasting = Login { access_token: Some("a".into()), ..Login::default() };
        assert!(!lasting.needs_refresh(i64::MAX));
    }

    #[test]
    fn the_old_refresh_token_stays_when_none_comes_back() {
        let mut login = Login { refresh_token: Some("refresh-1".into()), ..Login::default() };
        login.absorb(answer(None), 100);
        assert_eq!(login.refresh_token.as_deref(), Some("refresh-1"));
        assert_eq!(login.expires_at, Some(3700));
        login.absorb(answer(Some("refresh-2")), 100);
        assert_eq!(login.refresh_token.as_deref(), Some("refresh-2"));
    }

    #[test]
    fn a_full_day_of_refusals_needs_a_new_sign_in() {
        let mut login = Login::default();
        assert!(!login.note_denied(1_000));
        assert!(!login.note_denied(1_000 + DENIED_FOR_SECONDS - 1));
        assert!(login.note_denied(1_000 + DENIED_FOR_SECONDS));
        let mut recovered = Login::default();
        recovered.note_denied(1_000);
        assert!(recovered.note_accepted());
        assert!(!recovered.note_denied(1_000 + DENIED_FOR_SECONDS));
    }

    #[test]
    fn a_saved_login_reads_back() {
        let login = Login { client_id: Some("id".into()), reconnect_needed: true, ..Login::default() };
        let text = serde_json::to_string(&login).unwrap();
        assert_eq!(text, r#"{"client_id":"id","reconnect_needed":true}"#);
        assert_eq!(serde_json::from_str::<Login>(&text).unwrap(), login);
    }
}
