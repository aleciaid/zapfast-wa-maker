//! Optional Help Desk Ticketing API.
//!
//! The feature is off until the reader saves a token for it. The token lives
//! in the OS keychain, never in settings, logs, or a ticket. Every request is
//! HTTPS with a bearer token, and a ticket only carries what the reader typed
//! in the ticket form: never a whole chat, never media.

use std::time::Duration;

use serde_json::{Value, json};
use zeroize::Zeroizing;

/// Keychain service shared with the archive key.
const SERVICE: &str = "rocks.zapfast.ZapFast";
/// Keychain account holding the ticket API token.
const TOKEN_ACCOUNT: &str = "helpdesk-api-token";
/// How long one API request may take.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Longest API text kept in an error message.
const BODY_PREVIEW: usize = 200;

/// A ticket API address and the token sent to it.
///
/// The token is redacted from `Debug`, so a command or error can be logged
/// without carrying it.
#[derive(Clone)]
pub struct Config {
    base_url: String,
    token: Zeroizing<String>,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("base_url", &self.base_url)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl Config {
    /// A configuration for `base_url` and `token`, HTTPS only.
    pub fn new(base_url: &str, token: &str) -> Result<Self, String> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err("Enter the API base URL.".to_owned());
        }
        let url = reqwest::Url::parse(base)
            .map_err(|_| "The API base URL is not a valid URL.".to_owned())?;
        if url.scheme() != "https" {
            return Err("The Help Desk API must use HTTPS.".to_owned());
        }
        if url.host_str().is_none() {
            return Err("The API base URL needs a host.".to_owned());
        }
        let token = token.trim();
        if token.is_empty() {
            return Err("Enter the API token.".to_owned());
        }
        if token.chars().any(char::is_control) {
            return Err("The API token contains characters a header cannot carry.".to_owned());
        }
        Ok(Self {
            base_url: base.to_owned(),
            token: Zeroizing::new(token.to_owned()),
        })
    }

    fn client(&self) -> Result<reqwest::blocking::Client, String> {
        crate::proxy::https_ready();
        let mut builder = reqwest::blocking::Client::builder()
            .timeout(TIMEOUT)
            .https_only(true);
        if let Some(proxy) = crate::proxy::reqwest_proxy() {
            builder = builder.proxy(proxy);
        }
        builder
            .build()
            .map_err(|_| "The Help Desk client could not be created.".to_owned())
    }

    fn request(
        &self,
        method: reqwest::Method,
        path: &str,
    ) -> Result<reqwest::blocking::RequestBuilder, String> {
        Ok(self
            .client()?
            .request(method, format!("{}{}", self.base_url, path))
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", self.token.as_str()))
            .header("X-Api-Key", self.token.as_str()))
    }
}

/// What a ticket request asks the API to create.
#[derive(Debug)]
pub struct TicketDraft {
    pub subject: String,
    pub description: String,
    pub priority: String,
    pub customer_id: Option<i64>,
}

/// The fields of a created ticket this app keeps from the API's answer.
#[derive(Debug)]
pub struct CreatedTicket {
    pub ticket_id: String,
    pub status: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// What a status update answered.
#[derive(Debug)]
pub struct UpdatedTicket {
    pub status: String,
    pub updated_at: Option<String>,
}

/// Ticket priorities the API accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Urgent];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|priority| priority.as_str() == value.trim().to_ascii_lowercase())
    }
}

/// Ticket statuses the API accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Open,
    InProgress,
    Pending,
    Resolved,
    Closed,
}

impl Status {
    pub const ALL: [Self; 5] = [
        Self::Open,
        Self::InProgress,
        Self::Pending,
        Self::Resolved,
        Self::Closed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::InProgress => "in_progress",
            Self::Pending => "pending",
            Self::Resolved => "resolved",
            Self::Closed => "closed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value.trim().to_ascii_lowercase())
    }
}

/// The create-ticket form the window draws.
pub struct Form {
    pub chat: crate::model::ChatId,
    pub message: String,
    pub subject: String,
    pub description: String,
    pub priority: Priority,
    pub customer_id: String,
    pub submitting: bool,
}

/// The update-status form the window draws.
pub struct UpdateForm {
    pub chat: crate::model::ChatId,
    pub ticket_id: String,
    pub status: Status,
    pub notes: String,
    pub submitting: bool,
}

impl UpdateForm {
    /// The form for `ticket`, on its current status.
    pub fn for_ticket(ticket: &crate::archive::Ticket) -> Self {
        Self {
            chat: ticket.chat.clone(),
            ticket_id: ticket.ticket_id.clone(),
            status: Status::parse(&ticket.status).unwrap_or_default(),
            notes: String::new(),
            submitting: false,
        }
    }
}

/// The create form for one message: its first line seeds the subject and its
/// whole text the description, both editable before a send.
pub fn form_for(chat: &str, message: &str, text: &str, customer_id: Option<i64>) -> Form {
    let subject: String = text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(80)
        .collect();
    Form {
        chat: chat.to_owned(),
        message: message.to_owned(),
        subject,
        description: text.to_owned(),
        priority: Priority::default(),
        customer_id: customer_id.map_or_else(String::new, |id| id.to_string()),
        submitting: false,
    }
}

/// The token as the OS keychain holds it, if one is saved.
pub fn load_token() -> Result<Option<Zeroizing<String>>, String> {
    let store = platform_store()?;
    let entry = entry(&*store)?;
    match entry.get_secret() {
        Ok(secret) => Ok(Some(Zeroizing::new(
            String::from_utf8(secret).map_err(|_| "The saved API token is not text.".to_owned())?,
        ))),
        Err(keyring_core::Error::NoEntry) => Ok(None),
        Err(error) => Err(format!(
            "The OS keyring could not read the API token: {error}"
        )),
    }
}

/// Saves the token in the OS keychain.
pub fn save_token(token: &str) -> Result<(), String> {
    let store = platform_store()?;
    let entry = entry(&*store)?;
    entry
        .set_secret(token.as_bytes())
        .map_err(|error| format!("The OS keyring could not save the API token: {error}"))
}

/// Removes the saved token.
pub fn forget_token() -> Result<(), String> {
    let store = platform_store()?;
    let entry = entry(&*store)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!(
            "The OS keyring could not remove the API token: {error}"
        )),
    }
}

fn entry(store: &dyn keyring_core::api::CredentialStoreApi) -> Result<keyring_core::Entry, String> {
    store
        .build(SERVICE, TOKEN_ACCOUNT, None)
        .map_err(|error| format!("The OS keyring could not open the API token: {error}"))
}

fn platform_store() -> Result<std::sync::Arc<dyn keyring_core::api::CredentialStoreApi>, String> {
    #[cfg(target_os = "linux")]
    let store = zbus_secret_service_keyring_store::Store::new();
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new();
    let store: std::sync::Arc<dyn keyring_core::api::CredentialStoreApi> =
        store.map_err(|error| format!("The OS keyring could not be opened: {error}"))?;
    Ok(store)
}

/// Sends one ticket to the API.
///
/// No retry: a repeated POST could create a duplicate ticket.
pub fn create_ticket(config: &Config, draft: &TicketDraft) -> Result<CreatedTicket, String> {
    let mut body = json!({
        "subject": draft.subject.clone(),
        "description": draft.description.clone(),
        "priority": draft.priority.clone(),
    });
    if let Some(customer_id) = draft.customer_id {
        body["customer_id"] = json!(customer_id);
    }
    let bytes = serde_json::to_vec(&body)
        .map_err(|_| "The ticket request could not be encoded.".to_owned())?;
    let response = config
        .request(reqwest::Method::POST, "/tickets")?
        .header("Content-Type", "application/json")
        .body(bytes)
        .send()
        .map_err(send_error)?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let text = response.text().unwrap_or_default();
        return Err(api_error(status, &text));
    }
    let text = response
        .text()
        .map_err(|_| "The API's answer could not be read.".to_owned())?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| "The API answered with something other than JSON.".to_owned())?;
    let ticket = ticket_object(&value)
        .ok_or_else(|| "The API did not return a ticket object.".to_owned())?;
    let ticket_id =
        ticket_id(ticket).ok_or_else(|| "The API did not return a ticket ID.".to_owned())?;
    Ok(CreatedTicket {
        ticket_id,
        status: ticket_status(ticket).unwrap_or_else(|| "open".to_owned()),
        created_at: ticket_text(ticket, &["created_at", "createdAt"]),
        updated_at: ticket_text(ticket, &["updated_at", "updatedAt"]),
    })
}

/// Updates one ticket's status, with a note for its history.
pub fn update_ticket(
    config: &Config,
    ticket_id: &str,
    status: &str,
    notes: &str,
) -> Result<UpdatedTicket, String> {
    let path_id = url_segment(ticket_id)?;
    let body = json!({ "status": status, "notes": notes });
    let bytes = serde_json::to_vec(&body)
        .map_err(|_| "The ticket request could not be encoded.".to_owned())?;
    let response = config
        .request(reqwest::Method::PUT, &format!("/tickets/{path_id}"))?
        .header("Content-Type", "application/json")
        .body(bytes)
        .send()
        .map_err(send_error)?;
    if !response.status().is_success() {
        let code = response.status().as_u16();
        let text = response.text().unwrap_or_default();
        return Err(api_error(code, &text));
    }
    let text = response
        .text()
        .map_err(|_| "The API's answer could not be read.".to_owned())?;
    // A `204 No Content` answer still means the status changed.
    if text.trim().is_empty() {
        return Ok(UpdatedTicket {
            status: status.to_owned(),
            updated_at: None,
        });
    }
    let value: Value = serde_json::from_str(&text)
        .map_err(|_| "The API answered with something other than JSON.".to_owned())?;
    let ticket = ticket_object(&value).unwrap_or(&value);
    Ok(UpdatedTicket {
        status: ticket_status(ticket).unwrap_or_else(|| status.to_owned()),
        updated_at: ticket_text(ticket, &["updated_at", "updatedAt"]),
    })
}

/// Checks the address and token with the API's ticket listing.
///
/// The API documents no validation endpoint. `GET /tickets` is a read with no
/// side effect: a refusal tells whether the token is accepted, and an answer
/// that the listing is missing still proves the address is reachable.
pub fn test_connection(config: &Config) -> Result<String, String> {
    let response = config
        .request(reqwest::Method::GET, "/tickets")?
        .send()
        .map_err(send_error)?;
    match response.status().as_u16() {
        200..=299 => Ok("Connection succeeded. The API accepted the token.".to_owned()),
        401 => Err("The API refused the token (HTTP 401). Save a valid token.".to_owned()),
        403 => Err("The API forbade this token (HTTP 403).".to_owned()),
        404 | 405 => Ok(
            "The API is reachable but offers no ticket listing to check the token. Creating a ticket will confirm it."
                .to_owned(),
        ),
        429 => Err("The API is rate limiting requests (HTTP 429). Try again later.".to_owned()),
        code => Err(format!(
            "The API answered HTTP {code} while checking the connection."
        )),
    }
}

fn send_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "The Help Desk API did not answer in time.".to_owned()
    } else if error.is_connect() {
        "Could not reach the Help Desk API. Check the address and the network.".to_owned()
    } else {
        "The Help Desk request failed.".to_owned()
    }
}

fn api_error(code: u16, body: &str) -> String {
    let detail = server_message(body);
    let base = match code {
        401 => "The API token is not valid (HTTP 401).".to_owned(),
        403 => "The API refused this request (HTTP 403).".to_owned(),
        422 => "The API rejected the ticket fields (HTTP 422).".to_owned(),
        429 => "The API is rate limiting requests (HTTP 429). Try again later.".to_owned(),
        500..=599 => format!("The Help Desk API failed (HTTP {code})."),
        _ => format!("The Help Desk API answered HTTP {code}."),
    };
    match detail {
        Some(detail) => format!("{base} {detail}"),
        None => base,
    }
}

/// A short message the API put in a failed answer, if any.
fn server_message(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    let mut message = value
        .get("message")
        .or_else(|| value.get("error"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    if message.is_none()
        && let Some(errors) = value.get("errors").and_then(Value::as_object)
        && let Some(first) = errors.values().next()
    {
        message = first
            .as_array()
            .and_then(|list| list.first())
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| first.as_str().map(str::to_owned));
    }
    message.map(|text| {
        if text.chars().count() > BODY_PREVIEW {
            text.chars().take(BODY_PREVIEW).collect()
        } else {
            text
        }
    })
}

/// The ticket object in an answer, under the wrappers APIs commonly use.
fn ticket_object(value: &Value) -> Option<&Value> {
    for key in ["data", "ticket", "result"] {
        if let Some(inner) = value.get(key) {
            if id_of(inner).is_some() {
                return Some(inner);
            }
            for nested in ["ticket", "data"] {
                if let Some(ticket) = inner.get(nested) {
                    return Some(ticket);
                }
            }
        }
    }
    id_of(value).map(|_| value)
}

fn id_of(value: &Value) -> Option<String> {
    for key in ["id", "ticket_id", "ticketId", "number"] {
        let Some(field) = value.get(key) else {
            continue;
        };
        let text = match field {
            Value::String(text) => text.trim().to_owned(),
            Value::Number(number) => number.to_string(),
            _ => continue,
        };
        if !text.is_empty() {
            return Some(text);
        }
    }
    None
}

fn ticket_id(ticket: &Value) -> Option<String> {
    id_of(ticket)
}

fn ticket_status(ticket: &Value) -> Option<String> {
    ticket_text(ticket, &["status"]).map(|status| status.trim().to_ascii_lowercase())
}

fn ticket_text(ticket: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = ticket.get(*key).and_then(Value::as_str)
            && !text.trim().is_empty()
        {
            return Some(text.trim().to_owned());
        }
    }
    None
}

/// A ticket ID that is safe to place in a path.
fn url_segment(ticket_id: &str) -> Result<String, String> {
    let valid = !ticket_id.is_empty()
        && ticket_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if valid {
        Ok(ticket_id.to_owned())
    } else {
        Err("This ticket ID cannot be used in a request path.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_config_needs_https_and_a_token() {
        assert!(Config::new("http://example.com/api", "secret").is_err());
        assert!(Config::new("https://example.com/api", "").is_err());
        let config = Config::new("https://example.com/api/", "secret").unwrap();
        assert_eq!(config.base_url, "https://example.com/api");
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn a_ticket_is_found_under_common_wrappers() {
        let flat = serde_json::json!({ "id": 1024, "status": "OPEN" });
        assert_eq!(ticket_id(&flat).as_deref(), Some("1024"));
        assert_eq!(ticket_status(&flat).as_deref(), Some("open"));
        let wrapped =
            serde_json::json!({ "data": { "ticket_id": "A-7", "status": "in_progress" } });
        let ticket = ticket_object(&wrapped).unwrap();
        assert_eq!(ticket_id(ticket).as_deref(), Some("A-7"));
        assert_eq!(ticket_status(ticket).as_deref(), Some("in_progress"));
    }

    #[test]
    fn token_errors_say_what_to_do_without_the_body() {
        let said = api_error(401, "{\"message\":\"Bad token\"}");
        assert!(said.contains("401"));
        assert!(said.contains("Bad token"));
        let validation = api_error(422, "{\"errors\":{\"subject\":[\"Required\"]}}");
        assert!(validation.contains("Required"));
    }

    #[test]
    fn a_path_segment_refuses_a_ticket_id_with_a_slash() {
        assert!(url_segment("10/24").is_err());
        assert_eq!(url_segment("1024").unwrap(), "1024");
    }
}
