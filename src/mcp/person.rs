//! The steps only the athlete can take, for a tool the connector runs (spec
//! section 12.6, D378): typing a secret, opening a sign-in link, and pasting the
//! address a sign-in ended on.
//!
//! A secret or a one-time code never passes through the chat. The command asks
//! for it on a page this process serves on `127.0.0.1` (see [`super::page`]),
//! and the chat app is asked to open the page's link (MCP URL elicitation). A
//! provider's or a host's sign-in page is opened the same way. The app shows the
//! link and opens it only when the athlete agrees; neither the app nor its model
//! sees what is typed there.
//!
//! On MCP 2025-11-25 the connector asks the app directly, while the tool call
//! waits. On MCP 2026-07-28 a server may not ask the app anything, so the tool
//! returns an "input required" result with the link, and the app calls again
//! once the athlete has answered. The command keeps running between the two
//! calls, kept here under a random ID that is sealed into the request.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ElicitRequest, ElicitRequestParams,
    ElicitResult, ElicitationAction, InputRequest, InputRequests, InputRequiredResult, SealOptions,
};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::cli::runtime::AskPerson;

use super::catalog::ToolSpec;
use super::confirm;
use super::handler::{Backend, Executed, Handler, ToolCall};
use super::page::{self, escape, Page};
use super::run::Mode;

/// How long the athlete has for each step.
pub const WAIT: Duration = page::WAIT;

/// The key of the one link an "input required" result asks for.
const KEY: &str = "page";

/// What the athlete said about one link: not yet, opened, or declined.
#[derive(Default)]
pub struct Answer(AtomicU8);

impl Answer {
    pub fn set(&self, opened: bool) {
        self.0.store(if opened { 1 } else { 2 }, Ordering::SeqCst);
    }

    pub fn get(&self) -> Option<bool> {
        match self.0.load(Ordering::SeqCst) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }

    /// Wait for the answer, for at most `wait`.
    fn wait(&self, wait: Duration) -> Option<bool> {
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            if let Some(answer) = self.get() {
                return Some(answer);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        None
    }
}

/// One link the athlete is asked to open.
pub struct Link {
    pub url: String,
    pub message: String,
    pub answer: Arc<Answer>,
}

/// The pages for one tool call. The command calls these from its own thread.
pub struct Pages {
    links: mpsc::UnboundedSender<Link>,
    /// Set when the app cannot open links: the refusal every step gives.
    refusal: Option<String>,
}

impl Pages {
    pub fn new(links: mpsc::UnboundedSender<Link>, refusal: Option<String>) -> Pages {
        Pages { links, refusal }
    }

    fn ask(&self, url: String, message: String) -> Result<Arc<Answer>, String> {
        if let Some(refusal) = &self.refusal {
            return Err(refusal.clone());
        }
        let answer = Arc::new(Answer::default());
        open_answers().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Arc::downgrade(&answer));
        self.links
            .send(Link { url, message, answer: answer.clone() })
            .map_err(|_| "the chat app is gone, so nothing was saved".to_string())?;
        Ok(answer)
    }

    /// A page with one field: hidden for a secret, plain for an address.
    fn form(&self, prompt: &str, secret: bool) -> Result<String, String> {
        let label = prompt.trim().trim_end_matches(':').trim().to_string();
        let page = Page::open()?;
        let message = if secret {
            format!(
                "Open this page on your computer to {}. It goes straight to ath and never passes through the chat.",
                lowercase_first(&label)
            )
        } else {
            format!(
                "Open this page on your computer to {}. It holds a one-time sign-in code, so it goes straight to ath, not through the chat.",
                lowercase_first(&label)
            )
        };
        let answer = self.ask(page.address(), message)?;
        let nonce = page.nonce_field();
        let kind = if secret { "password" } else { "text" };
        let show = |error: Option<&str>| {
            let mut body = format!("<h1>{}</h1>", escape(&label));
            body.push_str(if secret {
                "<p>It goes straight to ath on this computer, which keeps it in your password store. It never passes through the chat or the AI app.</p>"
            } else {
                "<p>It holds a one-time sign-in code, so it goes straight to ath on this computer, not through the chat.</p>"
            });
            if let Some(error) = error {
                body.push_str(&format!("<p class=\"error\" role=\"alert\">{}</p>", escape(error)));
            }
            body.push_str(&format!(
                "<form method=\"post\">{nonce}<label>{}<input type=\"{kind}\" name=\"value\" autocomplete=\"off\" required></label><button type=\"submit\">Send to ath</button></form>",
                escape(&label)
            ));
            page::document("Athletic Standard", &body)
        };
        let accept = |form: &page::Form| match form.get("value").map(str::trim).filter(|value| !value.is_empty()) {
            Some(value) => Ok((
                value.to_string(),
                page::document(
                    "Athletic Standard",
                    "<h1>Sent</h1><p>ath has it. You can close this page and go back to the chat.</p>",
                ),
            )),
            None => Err("Type it in the field, then send it.".to_string()),
        };
        page.serve_while(WAIT, || answer.get() != Some(false), show, accept).map_err(|error| {
            if answer.get() == Some(false) {
                "the athlete did not open the page, so nothing was saved".to_string()
            } else {
                error
            }
        })
    }
}

fn lowercase_first(text: &str) -> String {
    let mut characters = text.chars();
    match characters.next() {
        Some(first) => first.to_lowercase().chain(characters).collect(),
        None => String::new(),
    }
}

impl AskPerson for Pages {
    fn secret(&self, prompt: &str) -> Result<String, String> {
        self.form(prompt, true)
    }

    fn open(&self, address: &str, purpose: &str) -> Result<(), String> {
        let answer = self.ask(address.to_string(), format!("Open this link to {purpose}."))?;
        match answer.wait(WAIT) {
            Some(true) => Ok(()),
            Some(false) => Err("the athlete did not open the sign-in page, so nothing was saved".to_string()),
            None => Err("the sign-in page was not opened in time, so nothing was saved".to_string()),
        }
    }

    fn paste(&self, prompt: &str) -> Result<String, String> {
        self.form(prompt, false)
    }
}

/// A command that is running and may ask for more links.
struct Job {
    running: JoinHandle<Result<Executed, String>>,
    links: mpsc::UnboundedReceiver<Link>,
}

/// A job waiting for the app's next call (MCP 2026-07-28).
struct Parked {
    job: Job,
    answer: Arc<Answer>,
    since: Instant,
}

/// Every link this process asked the athlete to open, so that all can be
/// declined when the app goes away.
fn open_answers() -> &'static Mutex<Vec<std::sync::Weak<Answer>>> {
    static OPEN: OnceLock<Mutex<Vec<std::sync::Weak<Answer>>>> = OnceLock::new();
    OPEN.get_or_init(|| Mutex::new(Vec::new()))
}

/// The app closed the connection: decline every link it was asked to open, so a
/// command that waits on a page or a sign-in ends now and saves nothing.
pub fn decline_all() {
    for answer in open_answers().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain(..) {
        if let Some(answer) = answer.upgrade() {
            answer.set(false);
        }
    }
    for (_, waiting) in parked().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain() {
        waiting.answer.set(false);
    }
}

fn parked() -> &'static Mutex<HashMap<String, Parked>> {
    static PARKED: OnceLock<Mutex<HashMap<String, Parked>>> = OnceLock::new();
    PARKED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Keep a job for the app's next call, and end jobs whose time ran out.
fn park(id: String, job: Job, answer: Arc<Answer>) {
    let mut parked = parked().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    parked.retain(|_, waiting| {
        let fresh = waiting.since.elapsed() < WAIT;
        if !fresh {
            waiting.answer.set(false);
        }
        fresh
    });
    parked.insert(id, Parked { job, answer, since: Instant::now() });
}

fn take(id: &str) -> Option<Parked> {
    parked().lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(id)
}

fn opens_links(context: &RequestContext<RoleServer>) -> bool {
    context
        .client_capabilities()
        .and_then(|capabilities| capabilities.elicitation)
        .is_some_and(|elicitation| elicitation.supports_url())
}

fn refusal(message: impl Into<String>) -> CallToolResponse {
    CallToolResult::error(vec![ContentBlock::text(message.into())]).into()
}

fn link_request(link: &Link, elicitation_id: String) -> ElicitRequestParams {
    ElicitRequestParams::UrlElicitationParams {
        meta: None,
        message: link.message.clone(),
        url: link.url.clone(),
        elicitation_id,
    }
}

fn random_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Run a tool that needs the athlete, such as `key set` or `connect whoop`.
pub async fn call<B: Backend>(
    handler: &Handler<B>,
    tool: &ToolSpec,
    call: ToolCall,
    request: &CallToolRequestParams,
    context: &RequestContext<RoleServer>,
) -> CallToolResponse {
    if confirm::modern(context) && request.request_state.is_some() {
        return resume(handler, request, context).await;
    }
    let refusal = (!opens_links(context)).then(|| {
        format!(
            "This app cannot open links, so ath cannot ask for a secret or a sign-in here. Run `ath {}` in a terminal on the computer instead.",
            tool.path.join(" ")
        )
    });
    let (sender, receiver) = mpsc::unbounded_channel();
    let pages: Arc<dyn AskPerson> = Arc::new(Pages::new(sender, refusal));
    let backend = handler.backend.clone();
    let access = handler.access.clone();
    let running = tokio::spawn(async move { backend.execute_person(call, access, pages).await });
    drive(handler, Job { running, links: receiver }, request, context).await
}

/// The app's next call on MCP 2026-07-28, with the athlete's answer.
async fn resume<B: Backend>(
    handler: &Handler<B>,
    request: &CallToolRequestParams,
    context: &RequestContext<RoleServer>,
) -> CallToolResponse {
    let state = request.request_state.as_deref().unwrap_or_default();
    let bound = confirm::binding(request, KEY);
    let Ok(id) = handler.codec.open_json_with::<String>(state, &bound) else {
        return refusal(
            "This request does not match the one ath started, so nothing was changed. Call the tool again.",
        );
    };
    let Some(waiting) = take(&id) else {
        return refusal("This step has ended, so nothing was changed. Call the tool again.");
    };
    let opened = request
        .input_responses
        .as_ref()
        .and_then(|responses| responses.get(KEY))
        .and_then(|response| serde_json::from_value::<ElicitResult>(response.clone()).ok())
        .is_some_and(|result| result.action == ElicitationAction::Accept);
    waiting.answer.set(opened);
    drive(handler, waiting.job, request, context).await
}

/// Pass each link the command asks for to the app, until the command ends.
async fn drive<B: Backend>(
    handler: &Handler<B>,
    mut job: Job,
    request: &CallToolRequestParams,
    context: &RequestContext<RoleServer>,
) -> CallToolResponse {
    let mut asking = true;
    loop {
        tokio::select! {
            finished = &mut job.running => {
                return match finished {
                    Ok(Ok(executed)) => super::handler::result(Mode::Run, &executed).into(),
                    Ok(Err(message)) => refusal(message),
                    Err(_) => refusal("the command stopped before it finished, so nothing may have been saved"),
                };
            }
            link = job.links.recv(), if asking => {
                let Some(link) = link else {
                    asking = false;
                    continue;
                };
                if confirm::modern(context) {
                    let id = random_id();
                    let bound = confirm::binding(request, KEY);
                    let options = SealOptions::new().associated_data(&bound).ttl(WAIT);
                    let Ok(state) = handler.codec.seal_json_with(&id, &options) else {
                        link.answer.set(false);
                        return refusal("ath could not hold this step open, so nothing was saved");
                    };
                    let mut requests = InputRequests::new();
                    requests.insert(
                        KEY.into(),
                        InputRequest::Elicitation(ElicitRequest::new(link_request(&link, String::new()))),
                    );
                    park(id, job, link.answer.clone());
                    return CallToolResponse::InputRequired(InputRequiredResult::new(Some(requests), Some(state)));
                }
                let answered = context.peer.create_elicitation_with_timeout(link_request(&link, random_id()), Some(WAIT)).await;
                link.answer.set(matches!(answered, Ok(result) if result.action == ElicitationAction::Accept));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_takes_the_secret_and_a_declined_link_fails() {
        let (sender, mut receiver) = mpsc::unbounded_channel();
        let pages = Arc::new(Pages::new(sender, None));
        let asking = pages.clone();
        let command = std::thread::spawn(move || asking.secret("Paste your WHOOP client secret: "));
        let link = receiver.blocking_recv().unwrap();
        assert!(link.message.starts_with("Open this page on your computer to paste your WHOOP client secret."));
        assert!(!link.url.contains("secret"), "the address names no secret: {}", link.url);
        link.answer.set(true);
        let page = send(&link.url, "GET", "");
        assert!(page.contains("type=\"password\""), "{page}");
        let marker = "name=\"nonce\" value=\"";
        let start = page.find(marker).unwrap() + marker.len();
        let nonce = &page[start..start + page[start..].find('"').unwrap()];
        let done = send(&link.url, "POST", &format!("nonce={nonce}&value=s3cret"));
        assert!(done.contains("You can close this page"), "{done}");
        assert_eq!(command.join().unwrap(), Ok("s3cret".to_string()));

        let asking = pages.clone();
        let command = std::thread::spawn(move || asking.open("https://provider.example/sign-in", "sign in to WHOOP"));
        let link = receiver.blocking_recv().unwrap();
        assert_eq!(link.url, "https://provider.example/sign-in");
        link.answer.set(false);
        assert!(command.join().unwrap().unwrap_err().contains("did not open the sign-in page"));

        let asking = pages.clone();
        let command = std::thread::spawn(move || asking.paste("Paste the address the browser landed on: "));
        let link = receiver.blocking_recv().unwrap();
        link.answer.set(false);
        assert!(command.join().unwrap().unwrap_err().contains("did not open the page"));
    }

    #[test]
    fn an_app_that_cannot_open_links_gets_the_terminal_command() {
        let (sender, _receiver) = mpsc::unbounded_channel();
        let pages = Pages::new(sender, Some("Run `ath key set` in a terminal".into()));
        assert_eq!(pages.secret("Paste your vercel key: ").unwrap_err(), "Run `ath key set` in a terminal");
        assert_eq!(pages.open("https://example.org", "sign in").unwrap_err(), "Run `ath key set` in a terminal");
    }

    fn send(address: &str, method: &str, body: &str) -> String {
        use std::io::{Read, Write};
        let rest = address.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = std::net::TcpStream::connect(host).unwrap();
        let origin = if method == "POST" { format!("Origin: http://{host}\r\n") } else { String::new() };
        write!(
            stream,
            "{method} /{path} HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }
}
