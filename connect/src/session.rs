//! One provider's requests for one run.
//!
//! A session holds the provider's login, keeps requests to its budget, and
//! applies the token and back-off rules to every data call:
//!
//! - The token is refreshed 5 minutes before it expires, under the refresh
//!   lock. A rotated refresh token is saved before the next request.
//! - A 401 refreshes the token once and tries the call once more.
//! - A 429, or Withings status 601, waits and tries again (`pace`). After the
//!   third wait the provider stops for this run.
//! - A day of only 401 or 403 answers marks the login as needing a new
//!   sign-in.
//! - Values that look like credentials are withheld from every JSON answer.

use std::cell::{Cell, RefCell};

use athleticstandard_core::limits::{MAX_PULL_FILE_BYTES, MAX_PULL_RESPONSE_BYTES};
use serde_json::Value;

use crate::error::ConnectError;
use crate::http::{self, Body, Client, Request, Response};
use crate::login::{Login, LoginStore};
use crate::oauth::{self, Credentials, Endpoints};
use crate::pace::{back_off, retry_after, Pacer, Waiter};
use crate::providers::{is_own_host, Connection, ProviderId, SignIn};
use crate::Result;

/// Withings statuses that mean the token was refused.
const WITHINGS_REFUSED: [i64; 5] = [100, 101, 102, 200, 401];

/// Withings' status for "too many requests".
pub const WITHINGS_THROTTLED: i64 = 601;

/// One provider's requests for one run.
pub struct Session<'a> {
    pub connection: &'static Connection,
    pub endpoints: Endpoints,
    client: Client,
    store: &'a dyn LoginStore,
    waiter: &'a dyn Waiter,
    start_seconds: i64,
    pacer: RefCell<Pacer>,
    login: RefCell<Login>,
    garmin_token: RefCell<Option<String>>,
    requests: Cell<usize>,
}

impl<'a> Session<'a> {
    /// A session with the saved login. `start_seconds` is now, in seconds
    /// since 1970; later times are counted on `waiter`.
    pub fn new(
        provider: ProviderId,
        endpoints: Endpoints,
        store: &'a dyn LoginStore,
        waiter: &'a dyn Waiter,
        start_seconds: i64,
    ) -> Result<Session<'a>> {
        let connection = provider.connection();
        let login = store.load(provider).filter(Login::is_signed_in).ok_or_else(|| {
            ConnectError::SignIn(format!("{} is not connected. Run ath connect {provider} first", connection.label))
        })?;
        if login.reconnect_needed {
            return Err(ConnectError::ReconnectNeeded { provider: connection.label, provider_id: provider.as_str() });
        }
        Ok(Session {
            connection,
            endpoints,
            client: Client::new(connection.label),
            store,
            waiter,
            start_seconds,
            pacer: RefCell::new(Pacer::new(connection.rate.interval())),
            login: RefCell::new(login),
            garmin_token: RefCell::new(None),
            requests: Cell::new(0),
        })
    }

    /// Seconds since 1970.
    pub fn now(&self) -> i64 {
        self.start_seconds + self.waiter.elapsed().as_secs() as i64
    }

    /// How many requests this session sent.
    pub fn request_count(&self) -> usize {
        self.requests.get()
    }

    /// Every secret in use, for checks that nothing printed holds one.
    pub fn secrets(&self) -> Vec<String> {
        let mut secrets: Vec<String> = self.login.borrow().secrets().into_iter().map(str::to_string).collect();
        secrets.extend(self.garmin_token.borrow().clone());
        secrets
    }

    /// The saved login as this session last saw it.
    pub fn login(&self) -> Login {
        self.login.borrow().clone()
    }

    fn label(&self) -> &'static str {
        self.connection.label
    }

    fn reconnect(&self) -> ConnectError {
        ConnectError::ReconnectNeeded { provider: self.label(), provider_id: self.connection.id.as_str() }
    }

    fn save(&self) -> Result<()> {
        self.store.save(self.connection.id, &self.login.borrow()).map_err(ConnectError::Store)
    }

    /// The token for the next request, refreshed or exchanged when needed.
    fn token(&self) -> Result<String> {
        if let SignIn::PersonalKey { .. } = self.connection.sign_in {
            if let Some(token) = self.garmin_token.borrow().clone() {
                return Ok(token);
            }
            return self.exchange_key();
        }
        if self.login.borrow().needs_refresh(self.now()) {
            self.refresh(None)?;
        }
        self.login.borrow().access_token.clone().ok_or_else(|| self.reconnect())
    }

    fn exchange_key(&self) -> Result<String> {
        let key = self.login.borrow().api_key.clone().ok_or_else(|| self.reconnect())?;
        self.pacer.borrow_mut().before_request(self.waiter);
        self.requests.set(self.requests.get() + 1);
        let token = crate::garmin_key::exchange(&self.client, &self.endpoints.token, &key)?;
        *self.garmin_token.borrow_mut() = Some(token.clone());
        Ok(token)
    }

    /// Refresh the token under the refresh lock. `refused` is a token the
    /// provider just refused; when another run already replaced it, the
    /// saved token is used without a refresh.
    fn refresh(&self, refused: Option<&str>) -> Result<()> {
        let oauth = self.connection.oauth().ok_or_else(|| self.reconnect())?;
        let _guard = self.store.lock(self.connection.id).map_err(ConnectError::Store)?;
        if let Some(saved) = self.store.load(self.connection.id) {
            let replaced = saved.access_token.is_some() && saved.access_token.as_deref() != refused;
            if replaced && !saved.needs_refresh(self.now()) && saved.access_token != self.login.borrow().access_token {
                *self.login.borrow_mut() = saved;
                return Ok(());
            }
        }
        let (client_id, secret, refresh_token) = {
            let login = self.login.borrow();
            (login.client_id.clone(), login.client_secret.clone(), login.refresh_token.clone())
        };
        let (Some(client_id), Some(secret), Some(refresh_token)) = (client_id, secret, refresh_token) else {
            return Err(self.reconnect());
        };
        if !oauth.refresh_tokens {
            return Err(self.reconnect());
        }
        self.pacer.borrow_mut().before_request(self.waiter);
        self.requests.set(self.requests.get() + 1);
        let credentials = Credentials { client_id: &client_id, client_secret: &secret };
        match oauth::refresh(&self.client, self.connection, oauth, &self.endpoints, credentials, &refresh_token) {
            Ok(answer) => {
                self.login.borrow_mut().absorb(answer, self.now());
                // Saved before anything else: the provider may refuse the old
                // refresh token from now on.
                self.save()
            }
            Err(error) if error.reconnect_needed() => {
                self.login.borrow_mut().reconnect_needed = true;
                let _ = self.save();
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Send a data request with the token rules and the back-off.
    fn send_authorized(&self, build: &dyn Fn(&str) -> Request, what: &str, limit: u64) -> Result<Response> {
        let mut retried = false;
        let mut slow_downs = 0;
        loop {
            let token = self.token()?;
            self.pacer.borrow_mut().before_request(self.waiter);
            self.requests.set(self.requests.get() + 1);
            let response = self.client.send_limited(&build(&token), what, limit)?;
            let withings = (self.connection.id == ProviderId::Withings)
                .then(|| withings_status(&response))
                .flatten()
                .filter(|status| *status != 0);
            if response.status == 429 || withings == Some(WITHINGS_THROTTLED) {
                match back_off(slow_downs, retry_after(response.header("retry-after"))) {
                    Some(wait) => {
                        self.waiter.wait(wait);
                        slow_downs += 1;
                        continue;
                    }
                    None => return Err(ConnectError::RateLimited { provider: self.label() }),
                }
            }
            let refused = response.status == 401 || withings.is_some_and(|status| WITHINGS_REFUSED.contains(&status));
            if refused && !retried {
                retried = true;
                match self.connection.sign_in {
                    SignIn::PersonalKey { .. } => {
                        *self.garmin_token.borrow_mut() = None;
                        continue;
                    }
                    SignIn::OAuth(oauth) if oauth.refresh_tokens => match self.refresh(Some(&token)) {
                        Ok(()) => continue,
                        Err(error) if error.reconnect_needed() => return Err(error),
                        Err(error) => return Err(error),
                    },
                    SignIn::OAuth(_) => {}
                }
            }
            if refused || response.status == 403 {
                let status = if refused { 401 } else { 403 };
                let day_of_refusals = self.login.borrow_mut().note_denied(self.now());
                self.save()?;
                if day_of_refusals {
                    return Err(self.reconnect());
                }
                return Err(ConnectError::Status { provider: self.label(), what: what.to_string(), status });
            }
            if let Some(status) = withings {
                return Err(ConnectError::Status {
                    provider: self.label(),
                    what: what.to_string(),
                    status: u16::try_from(status).unwrap_or(u16::MAX),
                });
            }
            if response.is_success() || (300..400).contains(&response.status) {
                if self.login.borrow_mut().note_accepted() {
                    self.save()?;
                }
                return Ok(response);
            }
            return Err(ConnectError::Status {
                provider: self.label(),
                what: what.to_string(),
                status: response.status,
            });
        }
    }

    fn json_answer(&self, response: &Response, what: &str) -> Result<Value> {
        let mut value = response.json(self.label(), what)?;
        let secrets = self.secrets();
        let secrets: Vec<&str> = secrets.iter().map(String::as_str).collect();
        http::withhold_credentials(&mut value, &secrets);
        Ok(value)
    }

    /// `GET <base><path>` as JSON. 204 and 404 are "no data" (`Value::Null`).
    pub fn get_json(&self, path: &str, what: &str) -> Result<Value> {
        let url = format!("{}{path}", self.endpoints.base);
        let response =
            match self.send_authorized(&|token| Request::get(url.clone()).bearer(token), what, MAX_PULL_RESPONSE_BYTES)
            {
                Err(ConnectError::Status { status: 404, .. }) => return Ok(Value::Null),
                other => other?,
            };
        if response.status == 204 || response.body.is_empty() {
            return Ok(Value::Null);
        }
        self.json_answer(&response, what)
    }

    /// `POST <base><path>` with a form, as JSON (Withings).
    pub fn post_form(&self, path: &str, form: &[(&str, String)], what: &str) -> Result<Value> {
        let url = format!("{}{path}", self.endpoints.base);
        let form: Vec<(String, String)> = form.iter().map(|(name, value)| (name.to_string(), value.clone())).collect();
        let response = self.send_authorized(
            &|token| Request::post_form(url.clone(), form.clone()).bearer(token),
            what,
            MAX_PULL_RESPONSE_BYTES,
        )?;
        self.json_answer(&response, what)
    }

    /// `POST <base><path>` with a JSON body, as JSON (Google roll-ups).
    pub fn post_json(&self, path: &str, body: &Value, what: &str) -> Result<Value> {
        let url = format!("{}{path}", self.endpoints.base);
        let response = self.send_authorized(
            &|token| {
                Request { method: "POST", url: url.clone(), headers: Vec::new(), body: Body::Json(body.clone()) }
                    .bearer(token)
            },
            what,
            MAX_PULL_RESPONSE_BYTES,
        )?;
        self.json_answer(&response, what)
    }

    /// Download a file. A redirect is followed only to HTTPS on one of the
    /// provider's own hosts, at most three times.
    pub fn download(&self, path: &str, what: &str) -> Result<Vec<u8>> {
        let mut url = format!("{}{path}", self.endpoints.base);
        for _ in 0..4 {
            let address = url.clone();
            let response =
                self.send_authorized(&|token| Request::get(address.clone()).bearer(token), what, MAX_PULL_FILE_BYTES)?;
            if !(300..400).contains(&response.status) {
                return Ok(response.body);
            }
            let location = response.header("location").unwrap_or_default().to_string();
            let next = if location.starts_with('/') { format!("{}{location}", origin(&url)) } else { location };
            let (scheme, host) = http::scheme_and_host(&next).unwrap_or_default();
            let same_origin = origin(&next) == origin(&self.endpoints.base);
            if !same_origin && !(scheme == "https" && is_own_host(&host, self.connection.file_hosts)) {
                return Err(ConnectError::ForeignHost { provider: self.label() });
            }
            url = next;
        }
        Err(ConnectError::Unreadable { provider: self.label(), what: what.to_string() })
    }
}

/// `scheme://host[:port]` of an address.
fn origin(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or_default()),
        None => String::new(),
    }
}

/// The `status` of a Withings answer, which arrives with HTTP 200.
fn withings_status(response: &Response) -> Option<i64> {
    serde_json::from_slice::<Value>(&response.body).ok()?.get("status")?.as_i64()
}
