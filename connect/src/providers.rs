//! The provider table (D352, D356).
//!
//! One table holds every provider an athlete might ask about. Each row says
//! whether the provider syncs automatically, how, what the athlete needs,
//! and, if not, why and who decided. The six providers that sync also carry
//! their connection: addresses, sign-in kind, scopes, the data `ath` reads,
//! window sizes, history limits, and the rate budget. `docs/sync.md` and
//! `ath connect list` are both made from this table.
//!
//! The field tables and the bug-fix rules behind these rows were adapted
//! from Open Wearables (MIT); see `NOTICE.md`. The Garmin rows are
//! Garmin's Personal API, which serves the Garmin Connect web paths. The
//! maintainer confirms each Garmin path with a real key (progress.md).

/// A provider `ath` can connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProviderId {
    Garmin,
    Polar,
    Whoop,
    Withings,
    Ultrahuman,
    Google,
}

impl ProviderId {
    /// Every provider that syncs, in table order.
    pub const ALL: [ProviderId; 6] = [
        ProviderId::Garmin,
        ProviderId::Polar,
        ProviderId::Whoop,
        ProviderId::Withings,
        ProviderId::Ultrahuman,
        ProviderId::Google,
    ];

    /// The name commands use, such as `polar`.
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderId::Garmin => "garmin",
            ProviderId::Polar => "polar",
            ProviderId::Whoop => "whoop",
            ProviderId::Withings => "withings",
            ProviderId::Ultrahuman => "ultrahuman",
            ProviderId::Google => "google",
        }
    }

    /// The provider with exactly this command name.
    pub fn from_name(name: &str) -> Option<ProviderId> {
        ProviderId::ALL.into_iter().find(|id| id.as_str() == name)
    }

    /// The name people know, such as `Google Health`.
    pub fn label(self) -> &'static str {
        self.connection().label
    }

    /// This provider's connection details.
    pub fn connection(self) -> &'static Connection {
        match self {
            ProviderId::Garmin => &GARMIN,
            ProviderId::Polar => &POLAR,
            ProviderId::Whoop => &WHOOP,
            ProviderId::Withings => &WITHINGS,
            ProviderId::Ultrahuman => &ULTRAHUMAN,
            ProviderId::Google => &GOOGLE,
        }
    }
}

impl std::fmt::Display for ProviderId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How the athlete signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    /// The athlete's own Garmin Personal API key, exchanged for a short-lived
    /// token on each run.
    PersonalKey { token_path: &'static str },
    /// OAuth 2 authorization code with the athlete's own client ID and secret.
    OAuth(OAuth),
}

/// Where the client secret goes in a token request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientAuth {
    /// An HTTP Basic `Authorization` header.
    Basic,
    /// `client_id` and `client_secret` in the form body.
    Body,
}

/// Where the browser goes after the athlete approves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirect {
    /// `http://127.0.0.1:<CALLBACK_PORT>/callback`, which `ath` listens on.
    Loopback,
    /// An HTTPS address the athlete registered. The provider refuses local
    /// addresses, so the athlete pastes back the address the browser lands on.
    PasteBack,
}

/// How the token request is shaped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenStyle {
    /// An ordinary OAuth 2 token request and answer.
    Standard,
    /// Withings: the form adds `action=requesttoken`, and the answer is
    /// wrapped in `{status, body}`.
    Withings,
}

/// How a login is cancelled at the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revoke {
    /// The provider has no way for an app to cancel a login. The athlete
    /// removes the app in the provider's own settings.
    None,
    /// `DELETE <base><path>`, where `{user}` is the provider's user ID.
    Delete { path: &'static str },
    /// `POST <url>` with the token, the client ID, and the secret in the form.
    PostToken { url: &'static str },
}

/// OAuth 2 details of one provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OAuth {
    pub authorize_url: &'static str,
    pub token_url: &'static str,
    pub scopes: &'static [&'static str],
    /// The text between scopes in the authorize address.
    pub scope_separator: &'static str,
    /// PKCE with S256, where the provider supports it.
    pub pkce: bool,
    pub client_auth: ClientAuth,
    pub redirect: Redirect,
    pub token_style: TokenStyle,
    /// Extra authorize parameters, such as Google's `access_type=offline`.
    pub authorize_extra: &'static [(&'static str, &'static str)],
    /// False when the provider issues no refresh token (Polar).
    pub refresh_tokens: bool,
    pub revoke: Revoke,
    /// Polar registers the user with `POST /v3/users` after sign-in.
    pub register_user: bool,
}

/// One kind of data a provider connection reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataKind {
    /// The name in match keys and messages, such as `sleep`.
    pub name: &'static str,
    /// What it holds, in plain words.
    pub description: &'static str,
    /// Days one request or page covers.
    pub window_days: u32,
    /// The most days back the provider serves, when it limits them.
    pub history_days: Option<u32>,
    /// The record type and name whose newest stored time a later pull
    /// starts from: `summary_type`, `metric`, or `quantity`. None is any.
    pub newest: (&'static str, Option<&'static str>),
}

/// A provider's request budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateBudget {
    pub requests: u32,
    pub per_seconds: u32,
}

impl RateBudget {
    /// The shortest time between two requests that keeps within the budget.
    pub fn interval(self) -> std::time::Duration {
        std::time::Duration::from_millis(u64::from(self.per_seconds) * 1000 / u64::from(self.requests.max(1)))
    }
}

/// What `ath` needs to read one provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub id: ProviderId,
    pub label: &'static str,
    /// The vendor name stored on sources, such as `polar`.
    pub vendor: &'static str,
    /// The source `data_route`, such as `polar_accesslink`.
    pub data_route: &'static str,
    pub base_url: &'static str,
    pub sign_in: SignIn,
    pub data: &'static [DataKind],
    pub rate: RateBudget,
    /// Hosts a downloaded file may come from. A host matches when it is one
    /// of these or ends in `.` and one of these.
    pub file_hosts: &'static [&'static str],
    /// Sentences `ath connect` prints before sign-in.
    pub notes: &'static [&'static str],
}

impl Connection {
    /// The data kind with this name.
    pub fn kind(&self, name: &str) -> Option<&'static DataKind> {
        self.data.iter().find(|kind| kind.name == name)
    }

    /// The OAuth details, for a provider that signs in with OAuth.
    pub fn oauth(&self) -> Option<&OAuth> {
        match &self.sign_in {
            SignIn::OAuth(oauth) => Some(oauth),
            SignIn::PersonalKey { .. } => None,
        }
    }
}

/// The days a first pull reads, before a provider's own limit.
pub const FIRST_PULL_DAYS: u32 = 90;

/// The days each later pull reads again before the newest stored record, so
/// late nights and re-scored sleep arrive.
pub const LOOK_BACK_DAYS: u32 = 3;

/// The loopback port `ath connect` listens on for the browser. The athlete
/// registers `http://127.0.0.1:48120/callback` with the provider.
pub const CALLBACK_PORT: u16 = 48120;

/// The path the browser comes back to on the loopback port.
pub const CALLBACK_PATH: &str = "/callback";

const fn kind(
    name: &'static str,
    description: &'static str,
    window_days: u32,
    history_days: Option<u32>,
    newest: (&'static str, Option<&'static str>),
) -> DataKind {
    DataKind { name, description, window_days, history_days, newest }
}

/// Garmin's Personal API. Every path is a Garmin Connect web path that the
/// Personal API serves; the maintainer confirms each with a real key.
pub static GARMIN: Connection = Connection {
    id: ProviderId::Garmin,
    label: "Garmin",
    vendor: "garmin",
    data_route: "garmin_api",
    base_url: "https://personal.connectapi.garmin.com",
    sign_in: SignIn::PersonalKey { token_path: GARMIN_TOKEN_PATH },
    data: &[
        kind("daily", "daily summaries", 31, None, ("provider_summary", Some("steps"))),
        kind("sleep", "sleep with naps and the sleep score", 31, None, ("sleep_session", None)),
        kind("stress", "stress and Body Battery", 31, None, ("provider_summary", Some("body_battery_highest"))),
        kind("hrv", "overnight HRV", 28, None, ("provider_summary", Some("last_night_hrv_average"))),
        kind("activities", "activities with their FIT files", 14, None, ("workout_session", None)),
    ],
    rate: RateBudget { requests: 60, per_seconds: 60 },
    file_hosts: &["garmin.com"],
    notes: &[
        "Garmin's Personal API terms limit a key to tools you use for your own purposes, so ath reads Garmin from your own computer.",
        "Create a Personal API key in Garmin Connect's developer settings, then paste it here.",
    ],
};

/// Garmin's key exchange path (maintainer check: confirm with a real key).
pub const GARMIN_TOKEN_PATH: &str = "/personalapitoken-service/personal-api/personal-api-key/token";
/// Garmin daily summary, one day per request (maintainer check).
pub const GARMIN_DAILY_PATH: &str = "/usersummary-service/usersummary/daily";
/// Garmin sleep with naps, one night per request (maintainer check).
pub const GARMIN_SLEEP_PATH: &str = "/wellness-service/wellness/dailySleepData";
/// Garmin stress and Body Battery, one day per request (maintainer check).
pub const GARMIN_STRESS_PATH: &str = "/wellness-service/wellness/dailyStress";
/// Garmin overnight HRV, one night per request (maintainer check).
pub const GARMIN_HRV_PATH: &str = "/hrv-service/hrv";
/// Garmin activity search, 50 per page (maintainer check).
pub const GARMIN_ACTIVITIES_PATH: &str = "/activitylist-service/activities/search/activities";
/// Garmin activities per page.
pub const GARMIN_ACTIVITY_PAGE: usize = 50;
/// An activity's original file: a zip that holds the FIT file (maintainer check).
pub const GARMIN_FIT_PATH: &str = "/download-service/files/activity";

/// Polar AccessLink.
pub static POLAR: Connection = Connection {
    id: ProviderId::Polar,
    label: "Polar",
    vendor: "polar",
    data_route: "polar_accesslink",
    base_url: "https://www.polaraccesslink.com",
    sign_in: SignIn::OAuth(OAuth {
        authorize_url: "https://flow.polar.com/oauth2/authorization",
        token_url: "https://polarremote.com/v2/oauth2/token",
        scopes: &["accesslink.read_all"],
        scope_separator: " ",
        pkce: false,
        client_auth: ClientAuth::Basic,
        redirect: Redirect::Loopback,
        token_style: TokenStyle::Standard,
        authorize_extra: &[],
        refresh_tokens: false,
        revoke: Revoke::Delete { path: "/v3/users/{user}" },
        register_user: true,
    }),
    data: &[
        kind(
            "exercises",
            "exercises with samples, heart rate zones, and routes",
            30,
            Some(30),
            ("workout_session", None),
        ),
        kind("sleep", "sleep", 28, Some(28), ("sleep_session", None)),
        kind(
            "nightly_recharge",
            "Nightly Recharge: overnight HRV and breathing",
            28,
            Some(28),
            ("point_measurement", Some("hrv_rmssd")),
        ),
        kind("activity", "daily activity", 28, Some(365), ("provider_summary", Some("steps"))),
        kind("cardio_load", "cardio load", 28, Some(365), ("provider_summary", Some("cardio_load"))),
        kind(
            "physical_info",
            "physical settings: maximum heart rate, thresholds, VO2max, and weight",
            1,
            Some(1),
            ("point_measurement", Some("vo2_max")),
        ),
    ],
    rate: RateBudget { requests: 500, per_seconds: 900 },
    file_hosts: &[],
    notes: &[
        "Register your own app at admin.polaraccesslink.com with the redirect address http://127.0.0.1:48120/callback.",
        "Polar serves 30 days of exercises and 28 days of sleep, so ath reads Polar at least every few weeks.",
    ],
};

/// WHOOP API v2.
pub static WHOOP: Connection = Connection {
    id: ProviderId::Whoop,
    label: "WHOOP",
    vendor: "whoop",
    data_route: "whoop_api",
    base_url: "https://api.prod.whoop.com/developer",
    sign_in: SignIn::OAuth(OAuth {
        authorize_url: "https://api.prod.whoop.com/oauth/oauth2/auth",
        token_url: "https://api.prod.whoop.com/oauth/oauth2/token",
        scopes: &["offline", "read:cycles", "read:sleep", "read:recovery", "read:workout", "read:body_measurement"],
        scope_separator: " ",
        pkce: false,
        client_auth: ClientAuth::Body,
        redirect: Redirect::Loopback,
        token_style: TokenStyle::Standard,
        authorize_extra: &[],
        refresh_tokens: true,
        revoke: Revoke::Delete { path: "/v2/user/access" },
        register_user: false,
    }),
    data: &[
        kind("cycles", "physiological cycles with strain", 30, None, ("provider_score", Some("day_strain"))),
        kind(
            "recovery",
            "recovery: score, resting heart rate, HRV, SpO2, and skin temperature",
            30,
            None,
            ("provider_score", Some("recovery")),
        ),
        kind("sleep", "sleep and naps", 30, None, ("sleep_session", None)),
        kind("workouts", "workouts with strain and heart rate zones", 30, None, ("workout_session", None)),
        kind(
            "body",
            "body measurements and the maximum heart rate setting",
            1,
            Some(1),
            ("point_measurement", Some("body_weight")),
        ),
    ],
    rate: RateBudget { requests: 100, per_seconds: 60 },
    file_hosts: &[],
    notes: &["Register your own app at developer.whoop.com with the redirect address http://127.0.0.1:48120/callback."],
};

/// Withings Public API.
pub static WITHINGS: Connection = Connection {
    id: ProviderId::Withings,
    label: "Withings",
    vendor: "withings",
    data_route: "withings_api",
    base_url: "https://wbsapi.withings.net",
    sign_in: SignIn::OAuth(OAuth {
        authorize_url: "https://account.withings.com/oauth2_user/authorize2",
        token_url: "https://wbsapi.withings.net/v2/oauth2",
        scopes: &["user.info", "user.metrics", "user.activity"],
        scope_separator: ",",
        pkce: false,
        client_auth: ClientAuth::Body,
        redirect: Redirect::PasteBack,
        token_style: TokenStyle::Withings,
        authorize_extra: &[],
        refresh_tokens: true,
        revoke: Revoke::None,
        register_user: false,
    }),
    data: &[
        kind("measures", "body measures: weight, body composition, blood pressure, heart rate, SpO2, and temperature", 30, None, ("point_measurement", None)),
        kind("activity", "daily activity", 30, None, ("provider_summary", Some("steps"))),
        kind("sleep", "sleep summaries", 30, None, ("sleep_session", None)),
        kind("sleep_hrv", "overnight HRV as RMSSD and SDNN", 1, None, ("point_measurement", Some("hrv_rmssd"))),
        kind("workouts", "workouts", 30, None, ("workout_session", None)),
    ],
    rate: RateBudget { requests: 120, per_seconds: 60 },
    file_hosts: &[],
    notes: &[
        "Withings refuses local redirect addresses. Register an HTTPS address you control, pass it with --redirect-uri, and paste back the address the browser lands on.",
    ],
};

/// Ultrahuman Partner API.
pub static ULTRAHUMAN: Connection = Connection {
    id: ProviderId::Ultrahuman,
    label: "Ultrahuman",
    vendor: "ultrahuman",
    data_route: "ultrahuman_api",
    base_url: "https://partner.ultrahuman.com/api/partners/v1",
    sign_in: SignIn::OAuth(OAuth {
        authorize_url: "https://auth.ultrahuman.com/authorise",
        token_url: "https://partner.ultrahuman.com/api/partners/oauth/token",
        scopes: &["ring_data", "profile"],
        scope_separator: " ",
        pkce: false,
        client_auth: ClientAuth::Body,
        redirect: Redirect::Loopback,
        token_style: TokenStyle::Standard,
        authorize_extra: &[],
        refresh_tokens: true,
        revoke: Revoke::PostToken { url: "https://partner.ultrahuman.com/api/partners/oauth/revoke" },
        register_user: false,
    }),
    data: &[kind(
        "metrics",
        "daily ring metrics: sleep, heart rate, HRV, temperature, steps, and Ultrahuman's scores",
        30,
        None,
        ("point_measurement", None),
    )],
    rate: RateBudget { requests: 60, per_seconds: 60 },
    file_hosts: &[],
    notes: &["Register your own app with Ultrahuman with the redirect address http://127.0.0.1:48120/callback."],
};

/// Google Health API v4, which replaced the Fitbit Web API.
pub static GOOGLE: Connection = Connection {
    id: ProviderId::Google,
    label: "Google Health",
    vendor: "google",
    data_route: "google_health_api",
    base_url: "https://health.googleapis.com",
    sign_in: SignIn::OAuth(OAuth {
        authorize_url: "https://accounts.google.com/o/oauth2/v2/auth",
        token_url: "https://oauth2.googleapis.com/token",
        scopes: &[
            "https://www.googleapis.com/auth/googlehealth.activity_and_fitness.readonly",
            "https://www.googleapis.com/auth/googlehealth.health_metrics_and_measurements.readonly",
            "https://www.googleapis.com/auth/googlehealth.sleep.readonly",
        ],
        scope_separator: " ",
        pkce: true,
        client_auth: ClientAuth::Body,
        redirect: Redirect::Loopback,
        token_style: TokenStyle::Standard,
        authorize_extra: &[("access_type", "offline"), ("prompt", "consent"), ("include_granted_scopes", "true")],
        refresh_tokens: true,
        revoke: Revoke::PostToken { url: "https://oauth2.googleapis.com/revoke" },
        register_user: false,
    }),
    data: &[
        kind(
            "daily_activity",
            "daily steps, distance, and active energy",
            30,
            None,
            ("provider_summary", Some("steps")),
        ),
        kind(
            "daily_heart",
            "daily resting heart rate and daily HRV",
            30,
            None,
            ("point_measurement", Some("resting_heart_rate")),
        ),
        kind("hrv", "HRV readings as RMSSD and SDNN", 7, None, ("point_measurement", Some("hrv_rmssd"))),
        kind(
            "vitals",
            "daily breathing rate, SpO2, sleep temperature, and VO2max",
            30,
            None,
            ("point_measurement", Some("respiratory_rate")),
        ),
        kind("body", "weight and body fat", 30, None, ("point_measurement", Some("body_weight"))),
        kind("sleep", "sleep", 30, None, ("sleep_session", None)),
        kind("exercise", "exercise sessions", 30, None, ("workout_session", None)),
    ],
    rate: RateBudget { requests: 60, per_seconds: 60 },
    file_hosts: &[],
    notes: &[
        "Create your own Google Cloud project with the Google Health API and a Desktop app client.",
        "Google signs out an app in testing mode every 7 days, so ath connect google is needed again after that.",
    ],
};

/// Whether a provider syncs automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syncs {
    Yes,
    /// No, but its files import.
    FileImport,
    No,
}

/// Who decided that a provider does not sync (D352).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecidedBy {
    ProviderTerms,
    NoAccessForIndividuals,
    NoCloudApi,
    ProviderShutApi,
    /// Open Wearables is a server the athlete runs, not a provider (D337).
    NotAProvider,
}

impl DecidedBy {
    /// The sentence the sync table shows.
    pub fn as_str(self) -> &'static str {
        match self {
            DecidedBy::ProviderTerms => "The provider's terms",
            DecidedBy::NoAccessForIndividuals => "The provider gives no access to individuals",
            DecidedBy::NoCloudApi => "The provider has no cloud API",
            DecidedBy::ProviderShutApi => "The provider shut its API",
            DecidedBy::NotAProvider => "It is a server the athlete runs, not a provider",
        }
    }
}

/// One row of the sync table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncRow {
    pub provider: &'static str,
    pub syncs: Syncs,
    pub how: &'static str,
    pub need: &'static str,
    /// Who decided, for a provider that does not sync.
    pub decided_by: Option<DecidedBy>,
    /// Why, for a provider that does not sync (D352).
    pub reason: Option<&'static str>,
    /// The connection, for a provider that syncs.
    pub connection: Option<ProviderId>,
}

const fn syncs(provider: &'static str, how: &'static str, need: &'static str, id: ProviderId) -> SyncRow {
    SyncRow { provider, syncs: Syncs::Yes, how, need, decided_by: None, reason: None, connection: Some(id) }
}

const fn not_synced(
    provider: &'static str,
    syncs: Syncs,
    how: &'static str,
    need: &'static str,
    decided_by: DecidedBy,
    reason: &'static str,
) -> SyncRow {
    SyncRow { provider, syncs, how, need, decided_by: Some(decided_by), reason: Some(reason), connection: None }
}

/// Every row of the sync table, in the order it is printed (spec 6.1, D352).
pub static SYNC_TABLE: &[SyncRow] = &[
    syncs("Garmin", "Personal API key", "Your own Garmin Personal API key", ProviderId::Garmin),
    syncs("Polar", "AccessLink (OAuth 2)", "Your own Polar developer app", ProviderId::Polar),
    syncs("WHOOP", "API v2 (OAuth 2)", "Your own WHOOP developer app", ProviderId::Whoop),
    syncs("Withings", "Public API (OAuth 2)", "Your own Withings developer app", ProviderId::Withings),
    syncs("Ultrahuman", "Partner API (OAuth 2)", "Your own Ultrahuman developer app", ProviderId::Ultrahuman),
    syncs(
        "Google Health",
        "Google Health API (OAuth 2)",
        "Your own Google Cloud project with the Google Health API",
        ProviderId::Google,
    ),
    not_synced(
        "Strava",
        Syncs::FileImport,
        "`ath import` of the bulk export",
        "The export from Strava's settings",
        DecidedBy::ProviderTerms,
        "Its API agreement from 1 June 2026 bans using API data with AI models, even with the athlete's consent, and bans aggregators.",
    ),
    not_synced(
        "Oura",
        Syncs::FileImport,
        "`ath import` of the membership export",
        "The export from Oura's membership hub",
        DecidedBy::ProviderTerms,
        "Its API agreement from 8 June 2026 bans giving API data to any AI model, even with consent.",
    ),
    not_synced(
        "Suunto",
        Syncs::FileImport,
        "`ath import` of FIT files",
        "FIT files from the Suunto app",
        DecidedBy::NoAccessForIndividuals,
        "It gives API access only to approved companies.",
    ),
    not_synced(
        "Coros",
        Syncs::FileImport,
        "`ath import` of FIT files",
        "FIT files from the Coros app",
        DecidedBy::NoAccessForIndividuals,
        "No API for individuals was found.",
    ),
    not_synced(
        "Apple Health",
        Syncs::FileImport,
        "`ath import` of the Health export",
        "The export from the Health app",
        DecidedBy::NoCloudApi,
        "The data lives only on the phone.",
    ),
    not_synced("Health Connect", Syncs::No, "—", "—", DecidedBy::NoCloudApi, "The data lives only on the phone."),
    not_synced("Samsung Health", Syncs::No, "—", "—", DecidedBy::NoCloudApi, "The data lives only on the phone."),
    not_synced(
        "Fitbit Web API",
        Syncs::No,
        "—",
        "Connect Google Health instead",
        DecidedBy::ProviderShutApi,
        "Fitbit shut it on 2 November 2026; the Google Health API replaces it.",
    ),
    not_synced(
        "Open Wearables files",
        Syncs::FileImport,
        "`ath import --mapping open-wearables`",
        "Files from an Open Wearables server you run",
        DecidedBy::NotAProvider,
        "This project replaced its pull with direct connections (D337).",
    ),
];

/// True when `host` is one of `hosts` or a subdomain of one.
pub fn is_own_host(host: &str, hosts: &[&str]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    hosts.iter().any(|own| host == *own || host.ends_with(&format!(".{own}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_syncing_provider_has_one_row_and_one_connection() {
        for id in ProviderId::ALL {
            assert_eq!(id.connection().id, id);
            assert_eq!(ProviderId::from_name(id.as_str()), Some(id));
            let rows: Vec<&SyncRow> = SYNC_TABLE.iter().filter(|row| row.connection == Some(id)).collect();
            assert_eq!(rows.len(), 1, "{id}");
            assert_eq!(rows[0].syncs, Syncs::Yes);
            assert!(rows[0].decided_by.is_none());
        }
        for row in SYNC_TABLE.iter().filter(|row| row.syncs != Syncs::Yes) {
            assert!(row.decided_by.is_some() && row.reason.is_some(), "{}", row.provider);
        }
    }

    #[test]
    fn data_kinds_are_named_once_and_have_windows() {
        for id in ProviderId::ALL {
            let connection = id.connection();
            let mut names: Vec<&str> = connection.data.iter().map(|kind| kind.name).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), connection.data.len(), "{id}");
            assert!(connection.data.iter().all(|kind| kind.window_days >= 1));
        }
        assert_eq!(GARMIN.kind("daily").unwrap().window_days, 31);
        assert_eq!(GARMIN.kind("hrv").unwrap().window_days, 28);
        assert_eq!(GARMIN.kind("activities").unwrap().window_days, 14);
        assert_eq!(POLAR.kind("exercises").unwrap().history_days, Some(30));
        assert_eq!(POLAR.kind("sleep").unwrap().history_days, Some(28));
    }

    #[test]
    fn own_hosts_match_only_the_provider() {
        assert!(is_own_host("garmin.com", &["garmin.com"]));
        assert!(is_own_host("connectapi.garmin.com", &["garmin.com"]));
        assert!(!is_own_host("garmin.com.example.org", &["garmin.com"]));
        assert!(!is_own_host("notgarmin.com", &["garmin.com"]));
    }

    #[test]
    fn budgets_give_an_interval() {
        assert_eq!(POLAR.rate.interval(), std::time::Duration::from_millis(1800));
        assert_eq!(GARMIN.rate.interval(), std::time::Duration::from_secs(1));
    }
}
