use crate::{save_settings, AppSettings, Res};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as BASE64_URL;
use base64::Engine;
use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_opener::OpenerExt;
use windows_sys::Win32::Foundation::{LocalFree, BOOL};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

const CLIENT_ID: Option<&str> = option_env!("GOOGLE_CLIENT_ID");
const CLIENT_SECRET: Option<&str> = option_env!("GOOGLE_CLIENT_SECRET");
pub const ENABLED: bool = CLIENT_ID.is_some() && CLIENT_SECRET.is_some();
const SCOPES: &str = "openid email https://www.googleapis.com/auth/calendar.events.owned.readonly";
const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";
const EVENTS_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const MAX_REQUEST_LINE: u64 = 8 * 1024;
const MAX_EVENTS_BYTES: u64 = 5_000_000;
const NOT_FOUND: &[u8] = b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const FETCH_EVERY: Duration = Duration::from_secs(15 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_secs(30);
const WARN_BEFORE_MIN: i64 = 15;
const LOOK_AHEAD_MIN: i64 = 24 * 60;


#[derive(Clone, Serialize)]
pub struct Event {
    id: String,
    title: String,
    start: String,
    end: String,
    link: String,
    #[serde(skip)]
    starts_at: DateTime<Utc>,
}

#[derive(Default)]
pub struct Upcoming(pub Mutex<Vec<Event>>);

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct IdClaims {
    email: String,
}

#[derive(Deserialize)]
struct EventList {
    #[serde(default)]
    items: Vec<ApiEvent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiEvent {
    id: String,
    summary: Option<String>,
    #[serde(default)]
    start: ApiTime,
    #[serde(default)]
    end: ApiTime,
    html_link: Option<String>,
    #[serde(default)]
    attendees: Vec<Attendee>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ApiTime {
    date_time: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attendee {
    #[serde(default, rename = "self")]
    is_self: bool,
    response_status: Option<String>,
}

fn client() -> Res<(&'static str, &'static str)> {
    match (CLIENT_ID, CLIENT_SECRET) {
        (Some(id), Some(secret)) => Ok((id, secret)),
        _ => Err("this build has no Google client ID".into()),
    }
}

fn random_token() -> Res<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(BASE64_URL.encode(bytes))
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

/// Copies DPAPI's output and frees it.
fn take_blob(ok: BOOL, out: CRYPT_INTEGER_BLOB) -> Res<Vec<u8>> {
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(out.pbData as _) };
    Ok(bytes)
}

/// Encrypts the refresh token with Windows DPAPI: only this Windows user on this PC can read it back.
pub fn protect(token: &str) -> Res<String> {
    let mut out = blob(&[]);
    let ok = unsafe {
        CryptProtectData(&blob(token.as_bytes()), std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    Ok(BASE64_URL.encode(take_blob(ok, out)?))
}

fn unprotect(stored: &str) -> Res<String> {
    let data = BASE64_URL.decode(stored)?;
    let mut out = blob(&[]);
    let ok = unsafe {
        CryptUnprotectData(&blob(&data), std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
    };
    Ok(String::from_utf8(take_blob(ok, out)?)?)
}

/// Runs Google's desktop sign-in (loopback redirect + PKCE) and returns (email, refresh token).
pub fn sign_in(app: &AppHandle) -> Res<(String, String)> {
    let (client_id, client_secret) = client()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = random_token()?;
    let state = random_token()?;
    let challenge = BASE64_URL.encode(Sha256::digest(verifier.as_bytes()));
    let url = Url::parse_with_params(
        AUTH_URL,
        &[
            ("client_id", client_id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )?;
    app.opener().open_url(url.as_str(), None::<&str>)?;
    let code = wait_for_code(&listener, &state)?;
    let tokens: Tokens = ureq::post(TOKEN_URL)
        .send_form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", &code),
            ("code_verifier", &verifier),
            ("redirect_uri", &redirect),
            ("grant_type", "authorization_code"),
        ])?
        .into_json()?;
    let refresh_token = tokens.refresh_token.ok_or("Google sent no refresh token")?;
    let id_token = tokens.id_token.ok_or("Google sent no ID token")?;
    let payload = id_token.split('.').nth(1).ok_or("malformed ID token")?;
    let claims: IdClaims = serde_json::from_slice(&BASE64_URL.decode(payload)?)?;
    Ok((claims.email, refresh_token))
}

/// Waits for Google's redirect. Only a request carrying our `state` ends the wait; anything else gets a 404.
fn wait_for_code(listener: &TcpListener, state: &str) -> Res<String> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + SIGN_IN_TIMEOUT;
    loop {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > deadline {
                    return Err("sign-in timed out".into());
                }
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut request_line = String::new();
        if let Err(e) = BufReader::new((&stream).take(MAX_REQUEST_LINE)).read_line(&mut request_line) {
            eprintln!("ignoring loopback connection: {e}");
            continue;
        }
        let target = request_line.split_whitespace().nth(1).unwrap_or("/");
        let params: Vec<(String, String)> = Url::parse(&format!("http://127.0.0.1{target}"))
            .map(|url| url.query_pairs().into_owned().collect())
            .unwrap_or_default();
        let param = |key: &str| params.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        if param("state").as_deref() != Some(state) {
            if let Err(e) = stream.write_all(NOT_FOUND) {
                eprintln!("failed to answer a stray loopback request: {e}");
            }
            continue;
        }
        return match param("code") {
            Some(code) => {
                reply(&mut stream, "Stretch Buddy can now see your calendar. You can close this tab.")?;
                Ok(code)
            }
            None => {
                reply(&mut stream, "Sign-in didn't finish. Go back to Stretch Buddy and try again.")?;
                Err(format!("sign-in failed: {}", param("error").unwrap_or_else(|| "no code".into())).into())
            }
        };
    }
}

fn reply(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let body = format!(
        "<!doctype html><meta charset=utf-8><title>Stretch Buddy</title>\
         <body style=\"font:18px system-ui,sans-serif;margin:64px;color:#231918;background:#fff8f6\"><p>{message}</p>"
    );
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Tells Google to cancel the stored refresh token. A 400 means Google already considers it invalid.
pub fn revoke(stored: &str) -> Res<()> {
    match ureq::post(REVOKE_URL).send_form(&[("token", &unprotect(stored)?)]) {
        Ok(_) | Err(ureq::Error::Status(400, _)) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Returns a fresh access token, or None when Google says the refresh token is no longer valid.
fn access_token(refresh_token: &str) -> Res<Option<String>> {
    let (client_id, client_secret) = client()?;
    let response = ureq::post(TOKEN_URL).send_form(&[
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("refresh_token", refresh_token),
        ("grant_type", "refresh_token"),
    ]);
    match response {
        Ok(response) => Ok(Some(response.into_json::<Tokens>()?.access_token)),
        Err(ureq::Error::Status(400, response)) => {
            let body = response.into_string()?;
            if body.contains("invalid_grant") {
                Ok(None)
            } else {
                Err(body.into())
            }
        }
        Err(e) => Err(e.into()),
    }
}

fn fetch_events(access_token: &str) -> Res<Vec<Event>> {
    let now = Utc::now();
    let response = ureq::get(EVENTS_URL)
        .set("Authorization", &format!("Bearer {access_token}"))
        .query("timeMin", &now.to_rfc3339_opts(SecondsFormat::Secs, true))
        .query("timeMax", &(now + TimeDelta::minutes(LOOK_AHEAD_MIN)).to_rfc3339_opts(SecondsFormat::Secs, true))
        .query("singleEvents", "true")
        .query("orderBy", "startTime")
        .query("maxResults", "20")
        .call()?;
    let list: EventList = serde_json::from_reader(response.into_reader().take(MAX_EVENTS_BYTES))?;
    let mut events = Vec::new();
    for item in list.items {
        let declined = item
            .attendees
            .iter()
            .any(|a| a.is_self && a.response_status.as_deref() == Some("declined"));
        let Some(start) = item.start.date_time else { continue }; // all-day events have no time to warn about
        if declined {
            continue;
        }
        let Ok(starts_at) = DateTime::parse_from_rfc3339(&start) else {
            eprintln!("skipping event {} with a bad start time: {start}", item.id);
            continue;
        };
        events.push(Event {
            starts_at: starts_at.with_timezone(&Utc),
            id: item.id,
            title: item.summary.unwrap_or_else(|| "(No title)".into()),
            start,
            end: item.end.date_time.unwrap_or_default(),
            link: item.html_link.unwrap_or_default(),
        });
    }
    Ok(events)
}

/// Fetches the next 24 hours of events into `Upcoming`. Forgets the account if Google revoked access.
pub fn sync(app: &AppHandle) -> Res<()> {
    let settings = app.state::<AppSettings>();
    let Some(stored) = settings.0.lock().unwrap().refresh_token.clone() else {
        app.state::<Upcoming>().0.lock().unwrap().clear();
        return Ok(());
    };
    let events = match access_token(&unprotect(&stored)?)? {
        Some(token) => fetch_events(&token)?,
        None => {
            let mut s = settings.0.lock().unwrap();
            s.email = None;
            s.refresh_token = None;
            s.calendar_lost = true;
            save_settings(app, &s)?;
            Vec::new()
        }
    };
    *app.state::<Upcoming>().0.lock().unwrap() = events;
    Ok(())
}

pub fn next(app: &AppHandle) -> Option<Event> {
    let now = Utc::now();
    app.state::<Upcoming>().0.lock().unwrap().iter().find(|e| e.starts_at > now).cloned()
}

/// The Google Calendar link of an upcoming event, looked up here so the webview never supplies a URL.
pub fn link(app: &AppHandle, id: &str) -> Option<String> {
    app.state::<Upcoming>()
        .0
        .lock()
        .unwrap()
        .iter()
        .find(|e| e.id == id && !e.link.is_empty())
        .map(|e| e.link.clone())
}

fn warn_due(app: &AppHandle, warned: &mut HashSet<String>) {
    let now = Utc::now();
    let due = app.state::<Upcoming>().0.lock().unwrap().iter().find_map(|e| {
        let key = format!("{}@{}", e.id, e.start);
        let in_window = e.starts_at > now && e.starts_at - TimeDelta::minutes(WARN_BEFORE_MIN) <= now;
        (in_window && !warned.contains(&key)).then(|| (key, e.clone()))
    });
    if let Some((key, event)) = due {
        warned.insert(key);
        if let Err(e) = app.emit_to("main", "event", &event) {
            eprintln!("failed to send calendar reminder: {e}");
        }
    }
}

pub fn watch(app: AppHandle) {
    let mut next_sync = Instant::now();
    let mut warned = HashSet::new();
    loop {
        if Instant::now() >= next_sync {
            next_sync = Instant::now()
                + match sync(&app) {
                    Ok(()) => FETCH_EVERY,
                    Err(e) => {
                        eprintln!("calendar sync failed: {e}");
                        RETRY_AFTER
                    }
                };
        }
        warn_due(&app, &mut warned);
        std::thread::sleep(TICK);
    }
}
