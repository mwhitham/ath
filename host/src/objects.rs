//! Attachment files in an S3-compatible bucket (D259). Every request is a short-lived
//! signed URL, so any service that speaks the S3 protocol works: Amazon S3,
//! Cloudflare R2, Railway buckets, Supabase Storage, MinIO, and others. Keys are
//! `<resource-id>/attachments/<stored name>`. The stored name contains the record ID,
//! so different files never share a key.
//!
//! Every request to the bucket goes through one HTTP client, which keeps its
//! connections open for the next request. A client for each request opened a
//! connection for each one, so deleting a record with 10,001 photos opened
//! 10,001 connections, which is slow, and can use up the computer's free ports.

use std::io::Read;
use std::time::Duration;

use rusty_s3::actions::{DeleteObject, GetObject, PutObject};
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};

use crate::config::{Config, S3Config};
use crate::error::{ApiError, ApiResult};

const SIGNED_FOR: Duration = Duration::from_secs(300);

/// The most of an answer's body that is read only to reuse its connection.
const DRAINED_BYTES: u64 = 64 * 1024;

#[derive(Clone)]
pub struct ObjectStore {
    bucket: Bucket,
    credentials: Credentials,
    /// The HTTP client of every request to the bucket. Its copies share one
    /// set of open connections.
    agent: ureq::Agent,
}

impl ObjectStore {
    pub fn new(config: &S3Config) -> Result<ObjectStore, String> {
        let endpoint = config.endpoint.parse().map_err(|error| format!("the bucket endpoint is not a URL: {error}"))?;
        let style = if config.path_style { UrlStyle::Path } else { UrlStyle::VirtualHost };
        let bucket = Bucket::new(endpoint, style, config.bucket.clone(), config.region.clone())
            .map_err(|error| format!("the bucket settings are not usable: {error}"))?;
        let credentials =
            Credentials::new(Config::secret(&config.access_key_env)?, Config::secret(&config.secret_key_env)?);
        Ok(ObjectStore { bucket, credentials, agent: ureq::AgentBuilder::new().build() })
    }

    pub fn key(resource_id: &str, stored_name: &str) -> String {
        format!("{resource_id}/attachments/{stored_name}")
    }

    pub async fn put(&self, key: &str, bytes: Vec<u8>) -> ApiResult<()> {
        let url = PutObject::new(&self.bucket, Some(&self.credentials), key).sign(SIGNED_FOR);
        let agent = self.agent.clone();
        blocking("storing an attachment", move || {
            agent
                .put(url.as_str())
                .timeout(Duration::from_secs(120))
                .send_bytes(&bytes)
                .map(drain)
                .map_err(|error| error.to_string())
        })
        .await
    }

    /// The object's bytes, or `None` when there is no such object.
    pub async fn get(&self, key: &str) -> ApiResult<Option<Vec<u8>>> {
        let url = GetObject::new(&self.bucket, Some(&self.credentials), key).sign(SIGNED_FOR);
        let agent = self.agent.clone();
        blocking("reading an attachment", move || {
            match agent.get(url.as_str()).timeout(Duration::from_secs(120)).call() {
                Ok(response) => {
                    let mut bytes = Vec::new();
                    response.into_reader().read_to_end(&mut bytes).map_err(|error| error.to_string())?;
                    Ok(Some(bytes))
                }
                Err(ureq::Error::Status(404, response)) => {
                    drain(response);
                    Ok(None)
                }
                Err(error) => Err(error.to_string()),
            }
        })
        .await
    }

    pub async fn delete(&self, key: &str) -> ApiResult<()> {
        let url = DeleteObject::new(&self.bucket, Some(&self.credentials), key).sign(SIGNED_FOR);
        let agent = self.agent.clone();
        blocking("removing an attachment", move || {
            match agent.delete(url.as_str()).timeout(Duration::from_secs(60)).call() {
                Ok(response) | Err(ureq::Error::Status(404, response)) => {
                    drain(response);
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            }
        })
        .await
    }

    /// A short-lived link a client can download the object from. Issue it only after
    /// the permission check (D259).
    pub fn download_link(&self, key: &str) -> String {
        GetObject::new(&self.bucket, Some(&self.credentials), key).sign(SIGNED_FOR).to_string()
    }
}

/// Read the rest of an answer, so its connection goes back to the client for
/// the next request. An answer that is not read to its end closes its
/// connection.
fn drain(response: ureq::Response) {
    let _ = std::io::copy(&mut response.into_reader().take(DRAINED_BYTES), &mut std::io::sink());
}

async fn blocking<T: Send + 'static>(
    context: &'static str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> ApiResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| ApiError::internal(context, error))?
        .map_err(|error| ApiError::internal(context, error))
}
