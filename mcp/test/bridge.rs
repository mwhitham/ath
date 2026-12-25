//! Exercise the actual companion request handler with invented accounts.
//! This executable is built only as a Cargo example. No switch in ath-bridge
//! can redirect a real key or a provider request to this fixture.
#[path = "../native/main.rs"]
pub mod native;

mod machine {
    use athleticstandard::{
        cli::Services,
        runtime::{
            gateway::GatewayEndpoints,
            keyring::{KeyRefusal, SecretStore},
        },
    };
    use athleticstandard_connect::pace::RecordingWaiter;
    use serde_json::{json, Value};
    use std::rc::Rc;

    pub fn root() -> Option<String> {
        let port = std::env::var("ATH_LAB_PORT").unwrap().parse::<u16>().unwrap();
        Some(format!("http://127.0.0.1:{port}"))
    }
    pub fn waiter() -> RecordingWaiter {
        RecordingWaiter::new()
    }
    pub fn now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp(1_786_492_800, 0).unwrap()
    }
    pub fn services() -> Services {
        Services {
            connect_root: root(),
            connect_now: Some(now().timestamp()),
            connect_waiter: Some(Rc::new(waiter())),
            connect_callback_port: Some(0),
            gateway_endpoints: Some(GatewayEndpoints::both(root().unwrap())),
            latest_version: || Ok(env!("CARGO_PKG_VERSION").to_string()),
            open_browser: |url| {
                let agent = ureq::AgentBuilder::new().redirects(0).build();
                if !url.starts_with(&(root().unwrap() + "/")) {
                    return Err("Expected a local test issuer".into());
                }
                let reply = agent.get(url).call().map_err(|e| e.to_string())?;
                if let Some(next) = reply.header("Location") {
                    if !next.starts_with("http://127.0.0.1:") {
                        return Err("Expected a local callback".into());
                    }
                    agent.get(next).call().map_err(|e| e.to_string())?;
                }
                Ok(())
            },
            ..Services::default()
        }
    }

    // Each invocation is a new process. The test server holds invented keys in memory.
    struct Fixture;
    fn request(op: &str, account: &str, value: Option<&str>) -> Value {
        ureq::AgentBuilder::new()
            .redirects(0)
            .build()
            .post(&format!("{}/test-store", root().unwrap()))
            .send_json(json!({"op":op,"account":account,"value":value}))
            .unwrap()
            .into_json()
            .unwrap()
    }
    impl SecretStore for Fixture {
        fn get(&self, account: &str) -> Option<String> {
            request("get", account, None).as_str().map(str::to_owned)
        }
        fn set(&self, account: &str, secret: &str) -> Result<(), KeyRefusal> {
            request("set", account, Some(secret));
            Ok(())
        }
        fn delete(&self, account: &str) {
            request("delete", account, None);
        }
    }
    pub fn secrets() -> Rc<dyn SecretStore> {
        Rc::new(Fixture)
    }
}
fn main() {
    let jobs = std::env::var("ATH_SCHEDULER_FOLDER").unwrap();
    assert!(!jobs.is_empty());
    machine::root().unwrap();
    native::main();
}
