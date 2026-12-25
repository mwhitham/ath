//! System services for the real companion. The lab links a separate implementation.
use athleticstandard::{
    cli::Services,
    runtime::keyring::{OsSecretStore, SecretStore},
};
use athleticstandard_connect::pace::RealWaiter;
use std::rc::Rc;

pub fn services() -> Services {
    Services::default()
}
pub fn secrets() -> Rc<dyn SecretStore> {
    Rc::new(OsSecretStore::for_this_system())
}
pub fn root() -> Option<String> {
    None
}
pub fn waiter() -> RealWaiter {
    RealWaiter::default()
}
pub fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}
