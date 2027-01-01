//! Every MCP tool through a real MCP client over HTTPS (spec section 18).
//! `ath-host` serves `/mcp` behind TLS, with a certificate authority and a
//! certificate for 127.0.0.1 that this test makes, as a deployment puts the host
//! behind a proxy with automatic HTTPS. rmcp's own client calls every tool and
//! `preview` as a chat app does, signed in with the host test kit's sign-in
//! service: once with the record on a linked computer, and once with a copy on
//! the host. Each step checks what was stored. The sweep is in
//! `tests/mcp_support`, which `tests/mcp_tools.rs` runs over standard input too.
//!
//! The linked computer runs the root crate's `link::answer` in this process, as
//! `ath mcp link --run` does on the athlete's computer, over a WebSocket through
//! the same TLS. Its commands find programs through this process's own `PATH`,
//! so this test points `PATH` at a folder of stand-ins before any call, and no
//! command reaches the real password store.

mod support;

#[path = "../../tests/mcp_support/mod.rs"]
mod mcp_support;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ath_host::config::{ConnectorConfig, DataService, Operator};
use athleticstandard::mcp::link::{self, ComputerMessage, HostMessage, PROTOCOL};
use athleticstandard::mcp::settings::Access;
use athleticstandard::model::RecordType;
use athleticstandard::store::read::ListOptions;
use futures_util::{SinkExt, StreamExt};
use mcp_support::{Client, Computer, Home, LocalRecord, Opener, Protocol, Record, Sweep};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use serde_json::{json, Value};
use support::{runtime, ConnectorProvider, ATHLETE_APP, AUDIENCE, COMPUTER_APP, PAGES_APP};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

// ---- TLS -----------------------------------------------------------------------------------

/// A certificate authority made for this test, and a certificate it signed for
/// 127.0.0.1. Clients trust only that authority.
struct Tls {
    client: Arc<rustls::ClientConfig>,
    acceptor: tokio_rustls::TlsAcceptor,
}

fn tls() -> Tls {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
    use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
    let authority_key = KeyPair::generate().unwrap();
    let mut authority = CertificateParams::new(Vec::<String>::new()).unwrap();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    authority.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::DigitalSignature];
    authority.distinguished_name.push(DnType::CommonName, "Athletic Standard test authority");
    let authority_certificate = authority.self_signed(&authority_key).unwrap();
    let issuer = Issuer::new(authority, authority_key);
    let host_key = KeyPair::generate().unwrap();
    let host = CertificateParams::new(vec!["127.0.0.1".to_string(), "localhost".to_string()]).unwrap();
    let host_certificate = host.signed_by(&host_key, &issuer).unwrap();

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let server = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![host_certificate.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(host_key.serialize_der())),
        )
        .unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(authority_certificate.der().clone()).unwrap();
    let client = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Tls { client: Arc::new(client), acceptor: tokio_rustls::TlsAcceptor::from(Arc::new(server)) }
}

/// Take TLS connections on `listener` and pass each one, decrypted, to the host.
async fn terminate_tls(
    listener: tokio::net::TcpListener,
    acceptor: tokio_rustls::TlsAcceptor,
    host: std::net::SocketAddr,
) {
    while let Ok((connection, _)) = listener.accept().await {
        let acceptor = acceptor.clone();
        tokio::spawn(async move {
            let Ok(mut secure) = acceptor.accept(connection).await else { return };
            let Ok(mut plain) = tokio::net::TcpStream::connect(host).await else { return };
            let _ = tokio::io::copy_bidirectional(&mut secure, &mut plain).await;
        });
    }
}

// ---- The host ------------------------------------------------------------------------------

/// `ath-host` in directory mode with the connector, reached only over HTTPS.
struct Hosted {
    /// `https://127.0.0.1:<port>`, the host's public address.
    url: String,
    state: ath_host::api::Shared,
    provider: ConnectorProvider,
    tls: Tls,
    _data: PathBuf,
}

fn hosted() -> Hosted {
    let provider = support::connector_provider();
    let data = support::temporary("ath-host-https-");
    let tls = tls();
    let (plain, secure) = runtime().block_on(async {
        let plain = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let secure = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        (plain, secure)
    });
    let url = format!("https://{}", secure.local_addr().unwrap());
    let mut config = support::config(&data, support::Mode::Directory, &format!("{}/jwks", provider.issuer));
    config.public_url = url.clone();
    config.sign_in.issuer = provider.issuer.clone();
    config.sign_in.allowed_clients = vec![ATHLETE_APP.into(), COMPUTER_APP.into()];
    config.operator = Some(Operator {
        name: "The test operator".into(),
        contact: "operator@example.org".into(),
        services: vec![DataService { name: "This test machine".into(), purpose: "stores the records".into() }],
    });
    config.connector = Some(ConnectorConfig {
        pages_client_id: PAGES_APP.into(),
        pages_client_secret_env: None,
        computer_client_id: Some(COMPUTER_APP.into()),
        scopes: ConnectorConfig::default_scopes(),
        test_photo_server: None,
    });
    let state = runtime().block_on(ath_host::start(config)).unwrap();
    let host = plain.local_addr().unwrap();
    runtime().spawn(ath_host::serve_until(plain, state.clone(), std::future::pending::<()>()));
    runtime().spawn(terminate_tls(secure, tls.acceptor.clone(), host));
    Hosted { url, state, provider, tls, _data: data }
}

impl Hosted {
    /// A chat app's token: its audience is the `/mcp` address.
    fn chat_token(&self, subject: &str) -> String {
        support::token_with(json!({
            "iss": self.provider.issuer, "sub": subject, "aud": format!("{}/mcp", self.url),
            "client_id": "chat-app", "name": subject, "exp": support::far_future(),
        }))
    }

    /// A token for the host API, as `ath host connect` and `ath mcp link` get one.
    fn api_token(&self, subject: &str, client: &str) -> String {
        support::token_with(json!({
            "iss": self.provider.issuer, "sub": subject, "aud": AUDIENCE, "azp": client,
            "name": subject, "exp": support::far_future(),
        }))
    }

    /// An HTTPS agent that trusts the test's authority and follows no redirect.
    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new().tls_config(self.tls.client.clone()).redirects(0).build()
    }

    /// rmcp's client on `/mcp`, over HTTPS, signed in as `subject`.
    fn client(&self, subject: &str, protocol: Protocol) -> Client {
        let http = reqwest::Client::builder().tls_backend_preconfigured((*self.tls.client).clone()).build().unwrap();
        let config = StreamableHttpClientTransportConfig::with_uri(format!("{}/mcp", self.url))
            .auth_header(self.chat_token(subject));
        // The transport starts its worker at once, so it is made inside the runtime.
        let _inside = runtime().enter();
        let transport = StreamableHttpClientTransport::with_client(http, config);
        Client::connect(runtime().handle(), transport, protocol).expect("the hosted connector greets the client")
    }

    /// A copy of the demo record on this host, as `ath host connect` makes one.
    fn host_copy(&self, subject: &str) -> String {
        let owner = format!("Bearer {}", self.api_token(subject, ATHLETE_APP));
        let created: Value = self
            .agent()
            .post(&format!("{}/v1/athletes", self.url))
            .set("Authorization", &owner)
            .send_json(json!({}))
            .unwrap()
            .into_json()
            .unwrap();
        let id = created["athlete_id"].as_str().unwrap().to_string();
        let restored = self
            .agent()
            .put(&format!("{}/v1/athletes/{id}/package", self.url))
            .set("Authorization", &owner)
            .send_bytes(&support::demo_package_zip())
            .unwrap();
        assert_eq!(restored.status(), 200);
        id
    }
}

// ---- The approval page --------------------------------------------------------------------

/// Approve a chat app with full access on the host's approval page, over
/// HTTPS, signed in at the provider as `subject`, as the athlete does in a
/// browser.
fn approve(hosted: &Hosted, link: &str, subject: &str) {
    let agent = hosted.agent();
    let mut cookies: HashMap<String, String> = HashMap::new();
    let keep = |response: &ureq::Response, cookies: &mut HashMap<String, String>| {
        for set in response.all("set-cookie") {
            let pair = set.split(';').next().unwrap_or_default();
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            assert!(set.contains("Secure"), "{set}");
            cookies.insert(name.to_string(), value.to_string());
        }
    };
    let header = |cookies: &HashMap<String, String>| {
        cookies.iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join("; ")
    };
    // Open the link, and follow the redirects through the sign-in provider.
    let mut url = link.to_string();
    let page = loop {
        let response = match agent.get(&url).set("Cookie", &header(&cookies)).call() {
            Ok(response) | Err(ureq::Error::Status(_, response)) => response,
            Err(error) => panic!("{url}: {error}"),
        };
        keep(&response, &mut cookies);
        let Some(location) = response.header("location").map(str::to_string) else {
            break response.into_string().unwrap();
        };
        let base = url.split('/').take(3).collect::<Vec<_>>().join("/");
        url = if location.starts_with('/') { format!("{base}{location}") } else { location };
        if url.contains("/authorize?") {
            url = format!("{url}&login_hint={subject}");
        }
    };
    let field = |name: &str| {
        let marker = format!("name=\"{name}\" value=\"");
        let start = page.find(&marker).unwrap_or_else(|| panic!("no {name} in {page}")) + marker.len();
        page[start..start + page[start..].find('"').unwrap()].to_string()
    };
    let fields = [
        ("csrf", field("csrf")),
        ("request", field("request")),
        ("record", field("record")),
        ("consent", "yes".to_string()),
        ("level", "full".to_string()),
    ];
    let form: Vec<(&str, &str)> = fields.iter().map(|(name, value)| (*name, value.as_str())).collect();
    let done = agent
        .post(&format!("{}/account/approve", hosted.url))
        .set("Cookie", &header(&cookies))
        .set("Origin", &hosted.url)
        .send_form(&form)
        .unwrap_or_else(|error| panic!("the approval failed: {error}"));
    assert_eq!(done.status(), 200);
}

/// Connect a chat app and approve it with full access when the host asks the
/// app to open its approval page.
fn approved_client(hosted: &Arc<Hosted>, subject: &str, protocol: Protocol) -> Client {
    let mut client = hosted.client(subject, protocol);
    let (approver, person) = (hosted.clone(), subject.to_string());
    let opener: Opener = Arc::new(move |url: &str| {
        assert!(url.starts_with(&format!("{}/account/approve?request=", approver.url)), "{url}");
        approve(&approver, url, &person);
        true
    });
    client.opens(Some(opener));
    let first = client.call("stats", json!({}));
    client.opens(None);
    let asked = client.asked();
    assert_eq!(asked.len(), 1, "the host asked the app to open its approval page: {asked:?}");
    assert!(asked[0]["url"].as_str().unwrap().starts_with("https://"), "{asked:?}");
    if protocol == Protocol::Initialize {
        // On MCP 2025-11-25 the call that asked returns the link too, and the next one runs.
        assert!(mcp_support::text(&first).contains("/account/approve?request="), "{first}");
        let again = client.call("stats", json!({}));
        assert_eq!(again["isError"], false, "{again}");
    } else {
        assert_eq!(first["isError"], false, "the call runs once the athlete approved: {first}");
    }
    client
}

// ---- A linked computer ----------------------------------------------------------------------

/// The stand-ins every command in this process finds on `PATH`, set once for
/// the whole test program. On macOS and Linux they are the password store's
/// own programs, keeping secrets in a folder; on Windows the folder is empty,
/// so PowerShell, which reaches Credential Manager, is not found. The computer
/// is never dropped, so its folder is under this run's own folder, which the
/// next run removes.
fn stand_ins() -> &'static Path {
    static STAND_INS: OnceLock<Computer> = OnceLock::new();
    let computer = STAND_INS.get_or_init(|| {
        let computer = Computer::new_in(&support::temporary("ath-host-stand-ins-"), true);
        std::env::set_var("PATH", &computer.bin);
        computer
    });
    &computer.bin
}

/// Link a computer over the WebSocket through TLS, as `ath mcp link --run`
/// does, and answer every call with `link::answer`.
fn link_computer(hosted: &Hosted, subject: &str, record: &Path, env: BTreeMap<String, String>) {
    stand_ins();
    let address = format!("{}/v1/links", hosted.url.replace("https://", "wss://"));
    let host = hosted.url.trim_start_matches("https://").to_string();
    let token = hosted.api_token(subject, COMPUTER_APP);
    let connector = tokio_rustls::TlsConnector::from(hosted.tls.client.clone());
    let database_id = LocalRecord(record.to_path_buf()).database_id();
    let hello = ComputerMessage::Hello {
        protocol: PROTOCOL,
        ath_version: "3.3.0".into(),
        database_id: Some(database_id),
        computer_id: None,
        new_link: false,
    };
    let record = record.to_path_buf();
    runtime().block_on(async move {
        let connection = tokio::net::TcpStream::connect(&host).await.unwrap();
        let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
        let secure = connector.connect(name, connection).await.expect("the host's certificate is trusted");
        let mut request = address.into_client_request().unwrap();
        request.headers_mut().insert("Authorization", format!("Bearer {token}").parse().unwrap());
        let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
            .max_frame_size(Some(48 << 20))
            .max_message_size(Some(48 << 20));
        let (mut socket, _) = tokio_tungstenite::client_async_with_config(request, secure, Some(config)).await.unwrap();
        socket.send(Message::Text(serde_json::to_string(&hello).unwrap().into())).await.unwrap();
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                let welcome: HostMessage = serde_json::from_str(&text).unwrap();
                assert!(matches!(welcome, HostMessage::Welcome { .. }), "{welcome:?}");
            }
            other => panic!("the host answered {other:?}"),
        }
        let (mut sink, mut stream) = socket.split();
        let (answers, mut outgoing) = tokio::sync::mpsc::unbounded_channel::<ComputerMessage>();
        tokio::spawn(async move {
            while let Some(answer) = outgoing.recv().await {
                if sink.send(Message::Text(serde_json::to_string(&answer).unwrap().into())).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                let Message::Text(text) = message else { continue };
                let message: HostMessage = serde_json::from_str(&text).unwrap();
                let (record, env, answers) = (record.clone(), env.clone(), answers.clone());
                tokio::spawn(async move {
                    let answer =
                        tokio::task::spawn_blocking(move || link::answer(message, &record, &env, &Access::Full))
                            .await
                            .unwrap();
                    if let Some(answer) = answer {
                        let _ = answers.send(answer);
                    }
                });
            }
        });
    });
}

// ---- The copy on the host -------------------------------------------------------------------

/// The copy of a record on the host, read through the host's own storage.
struct HostCopy<'a> {
    hosted: &'a Hosted,
    id: String,
}

impl HostCopy<'_> {
    fn read<T: Send + 'static>(
        &self,
        read: impl FnOnce(&athleticstandard::store::Store) -> athleticstandard::Result<T> + Send + 'static,
    ) -> T {
        runtime().block_on(self.hosted.state.storage.read(&self.id, read)).unwrap()
    }
}

impl Record for HostCopy<'_> {
    fn records(&self, record_type: Option<&str>) -> Vec<Value> {
        let options = ListOptions {
            record_type: record_type.map(|name| RecordType::parse(name).unwrap()),
            include_deleted: false,
            limit: 10_000,
        };
        self.read(move |store| store.list_records(&options)).iter().map(|record| record.to_value()).collect()
    }

    fn record(&self, record_id: &str) -> Option<Value> {
        let id = record_id.to_string();
        self.read(move |store| store.get_record(&id)).map(|record| record.to_value())
    }

    fn history(&self, record_id: &str) -> Vec<Value> {
        let id = record_id.to_string();
        self.read(move |store| store.revisions(&id)).iter().map(|revision| revision.to_value()).collect()
    }

    fn database_id(&self) -> String {
        self.read(|store| Ok(store.metadata().database_id.clone()))
    }

    fn file(&self) -> Option<PathBuf> {
        None
    }
}

// ---- Tests ------------------------------------------------------------------------------------

#[test]
fn a_chat_app_without_a_sign_in_is_told_where_to_sign_in_over_https() {
    let hosted = hosted();
    let http = reqwest::Client::builder().tls_backend_preconfigured((*hosted.tls.client).clone()).build().unwrap();
    let _inside = runtime().enter();
    let transport = StreamableHttpClientTransport::with_client(
        http,
        StreamableHttpClientTransportConfig::with_uri(format!("{}/mcp", hosted.url)),
    );
    let refused = Client::connect(runtime().handle(), transport, Protocol::Initialize).err().expect("a 401");
    let challenge = refused.auth_challenge().expect("a sign-in challenge").to_string();
    let metadata = format!("{}/.well-known/oauth-protected-resource/mcp", hosted.url);
    assert!(challenge.contains(&format!("resource_metadata=\"{metadata}\"")), "{challenge}");
    // The page it points to names this host's HTTPS address and the sign-in provider.
    let found: Value = hosted.agent().get(&metadata).call().unwrap().into_json().unwrap();
    assert_eq!(found["resource"], format!("{}/mcp", hosted.url));
    assert_eq!(found["authorization_servers"], json!([hosted.provider.issuer]));
}

/// The stand-ins' folder is under this run's own folder, which the next run of
/// this test program removes. Rust never drops a value in a `static`, so a
/// folder made straight in the temporary folder would stay after every run.
#[test]
fn the_stand_ins_folder_is_under_this_runs_folder() {
    let run = support::temporary("ath-host-run-");
    let run = run.parent().unwrap();
    assert!(stand_ins().starts_with(run), "{} is not under {}", stand_ins().display(), run.display());
}

#[test]
fn every_tool_on_a_linked_computer_over_https() {
    let hosted = Arc::new(hosted());
    let computer = Computer::new(true);
    link_computer(&hosted, "athlete-linked", &computer.record, computer.env());
    let mut client = approved_client(&hosted, "athlete-linked", Protocol::Discover);
    let record = LocalRecord(computer.record.clone());
    let plan = Sweep { home: Home::Linked, computer: Some(&computer), conflicting_package: None };
    mcp_support::sweep(&mut client, &record, &plan);
    // Nothing was stored on the host for this athlete.
    let owner = format!("Bearer {}", hosted.api_token("athlete-linked", ATHLETE_APP));
    let mine: Value = hosted
        .agent()
        .get(&format!("{}/v1/athletes", hosted.url))
        .set("Authorization", &owner)
        .call()
        .unwrap()
        .into_json()
        .unwrap();
    assert_eq!(mine["athletes"], json!([]), "{mine}");
}

#[test]
fn every_tool_on_the_copy_on_the_host_over_https() {
    let hosted = Arc::new(hosted());
    let id = hosted.host_copy("athlete-copy");
    let mut client = approved_client(&hosted, "athlete-copy", Protocol::Initialize);
    let record = HostCopy { hosted: &hosted, id: id.clone() };
    let plan = Sweep { home: Home::HostCopy, computer: None, conflicting_package: None };
    mcp_support::sweep(&mut client, &record, &plan);
    // The sweep's erase went through the host's own erasure: the goal has a
    // note in the directory, and every note is completed.
    let directory = &hosted.state.directory;
    let notes = runtime().block_on(directory.erasure_intents(&id)).unwrap();
    assert!(notes.iter().any(|(_, record_id, _)| record_id == mcp_support::GOAL), "{notes:?}");
    assert!(runtime().block_on(directory.unfinished_erasure_intents()).unwrap().is_empty());
}
