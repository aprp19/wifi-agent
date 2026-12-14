//! The MikroTik RouterOS REST API (RouterOS 7.1+): `PUT /rest/ip/hotspot/user` makes a hotspot
//! login, exactly as `curl -u user:pass -X PUT .../rest/ip/hotspot/user -d {...}` does.

use crate::config::Settings;
use serde_json::{Value, json};
use std::time::Duration;

pub struct Router {
    http: reqwest::Client,
    base: String,
    user: String,
    password: String,
    profile: String,
}

/// What the agent asks the router to make.
pub struct Login<'a> {
    pub username: &'a str,
    pub password: &'a str,
    pub limit_uptime_seconds: u64,
    pub comment: &'a str,
}

/// RouterOS time: `9h30m`, `1d2h`. It has no unit above weeks, and seconds are not needed.
pub fn routeros_duration(seconds: u64) -> String {
    let minutes = (seconds / 60).max(1);
    let (d, h, m) = (minutes / 1440, (minutes % 1440) / 60, minutes % 60);
    let mut out = String::new();
    if d > 0 {
        out += &format!("{d}d");
    }
    if h > 0 {
        out += &format!("{h}h");
    }
    if m > 0 {
        out += &format!("{m}m");
    }
    out
}

impl Router {
    pub fn new(s: &Settings, password: &str) -> Result<Self, String> {
        if s.router_user.is_empty() {
            return Err("Router user is not set".into());
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .danger_accept_invalid_certs(s.router_https && s.router_accept_invalid_cert)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            http,
            base: s.router_base(),
            user: s.router_user.clone(),
            password: password.to_string(),
            profile: s.hotspot_profile.clone(),
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{}/rest/{path}", self.base)
    }

    /// The router's own words for a refusal: `{"error":400,"message":"Bad Request","detail":"..."}`.
    fn refusal(status: reqwest::StatusCode, body: &Value) -> String {
        let detail = body["detail"].as_str().or(body["message"].as_str()).unwrap_or("no detail");
        match status.as_u16() {
            401 => "Router refused the user name or password (401)".into(),
            _ => format!("Router answered {}: {detail}", status.as_u16()),
        }
    }

    fn transport(e: reqwest::Error) -> String {
        if e.is_timeout() {
            "Router did not answer in time. Is the address right and reachable from this PC?".into()
        } else if e.is_connect() {
            "Could not connect to the router. Check the address and port, and that the www service is on.".into()
        } else {
            format!("Router request failed: {e}")
        }
    }

    /// Reads the router's identity, which proves address, port and password at once.
    pub async fn ping(&self) -> Result<String, String> {
        let res = self
            .http
            .get(self.url("system/resource"))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .map_err(Self::transport)?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(Self::refusal(status, &body));
        }
        let board = body["board-name"].as_str().unwrap_or("MikroTik");
        let version = body["version"].as_str().unwrap_or("?");
        Ok(format!("{board}, RouterOS {version}"))
    }

    /// Makes the login and returns the router's id for it. A login with this name and password
    /// that is already there counts as made: the agent may have lost the answer last time.
    pub async fn create(&self, login: &Login<'_>) -> Result<String, String> {
        let body = json!({
            "name": login.username,
            "password": login.password,
            "profile": self.profile,
            "limit-uptime": routeros_duration(login.limit_uptime_seconds),
            "comment": login.comment,
        });
        let res = self
            .http
            .put(self.url("ip/hotspot/user"))
            .basic_auth(&self.user, Some(&self.password))
            .json(&body)
            .send()
            .await
            .map_err(Self::transport)?;
        let status = res.status();
        let reply: Value = res.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(reply[".id"].as_str().unwrap_or_default().to_string());
        }
        let detail = reply["detail"].as_str().unwrap_or_default();
        if status.as_u16() == 400 && detail.contains("already have") {
            if let Some(id) = self.existing(login).await? {
                return Ok(id);
            }
            return Err(format!("A different login named {} already exists on the router", login.username));
        }
        Err(Self::refusal(status, &reply))
    }

    async fn existing(&self, login: &Login<'_>) -> Result<Option<String>, String> {
        let res = self
            .http
            .get(self.url("ip/hotspot/user"))
            .query(&[("name", login.username)])
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .map_err(Self::transport)?;
        let status = res.status();
        let rows: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(Self::refusal(status, &rows));
        }
        Ok(rows
            .as_array()
            .and_then(|a| a.iter().find(|r| r["password"].as_str() == Some(login.password)))
            .and_then(|r| r[".id"].as_str())
            .map(str::to_string))
    }
}

/// RouterOS time such as `1w2d3h4m5s` or `9h`, in seconds. Unknown text reads as 0.
pub fn parse_duration(text: &str) -> u64 {
    let (mut total, mut number) = (0u64, 0u64);
    for c in text.chars() {
        if let Some(d) = c.to_digit(10) {
            number = number.saturating_mul(10).saturating_add(d as u64);
        } else {
            let unit = match c {
                'w' => 604_800,
                'd' => 86_400,
                'h' => 3_600,
                'm' => 60,
                's' => 1,
                _ => 0,
            };
            total = total.saturating_add(number.saturating_mul(unit));
            number = 0;
        }
    }
    total
}

/// The unix time a login is owed until, from the `until=<unix>` the agent wrote in its comment.
/// Only logins the agent made (`PELITA ...`) have one.
pub fn until_of(comment: &str) -> Option<i64> {
    if !comment.starts_with("PELITA") {
        return None;
    }
    comment
        .split_whitespace()
        .find_map(|word| word.strip_prefix("until="))
        .and_then(|n| n.parse().ok())
}

/// The guest's name the agent wrote after the stamp: `PELITA until=123 Rina Kusuma` gives
/// `Rina Kusuma`. Empty when the comment holds only the login's own name.
pub fn label_of(comment: &str, username: &str) -> String {
    let words: Vec<&str> = comment
        .split_whitespace()
        .skip(1)
        .filter(|w| !w.starts_with("until="))
        .collect();
    let text = words.join(" ");
    if text == username { String::new() } else { text }
}

/// A login on the router with what it has used and whether someone is on it right now.
#[derive(Clone, serde::Serialize, Default, Debug)]
pub struct LoginRow {
    pub id: String,
    pub username: String,
    /// Who it was made for, from the comment; may be empty.
    pub label: String,
    pub until: Option<i64>,
    pub limit_seconds: u64,
    pub used_seconds: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub online: bool,
    pub address: String,
    pub mac: String,
    pub session_seconds: u64,
    /// Ids of this login's live sessions, for kicking.
    #[serde(skip)]
    pub session_ids: Vec<String>,
}

fn number(v: &Value) -> u64 {
    v.as_str().and_then(|s| s.parse().ok()).unwrap_or(0)
}

impl Router {
    async fn list(&self, path: &str) -> Result<Vec<Value>, String> {
        let res = self
            .http
            .get(self.url(path))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .map_err(Self::transport)?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(Self::refusal(status, &body));
        }
        Ok(body.as_array().cloned().unwrap_or_default())
    }

    async fn remove(&self, path: &str, id: &str) -> Result<(), String> {
        let res = self
            .http
            .delete(self.url(&format!("{path}/{id}")))
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await
            .map_err(Self::transport)?;
        let status = res.status();
        if status.is_success() || status.as_u16() == 404 {
            return Ok(()); // already gone is as good as removed
        }
        let body: Value = res.json().await.unwrap_or(Value::Null);
        Err(Self::refusal(status, &body))
    }

    /// Every login the agent made, with who is on it now. Others' logins are left out.
    pub async fn logins(&self) -> Result<Vec<LoginRow>, String> {
        let users = self.list("ip/hotspot/user").await?;
        let active = self.list("ip/hotspot/active").await?;
        let mut rows: Vec<LoginRow> = users
            .iter()
            .filter(|u| u["comment"].as_str().is_some_and(|c| c.starts_with("PELITA")))
            .map(|u| LoginRow {
                id: u[".id"].as_str().unwrap_or_default().to_string(),
                username: u["name"].as_str().unwrap_or_default().to_string(),
                label: label_of(u["comment"].as_str().unwrap_or_default(), u["name"].as_str().unwrap_or_default()),
                until: until_of(u["comment"].as_str().unwrap_or_default()),
                limit_seconds: parse_duration(u["limit-uptime"].as_str().unwrap_or_default()),
                used_seconds: parse_duration(u["uptime"].as_str().unwrap_or_default()),
                bytes_in: number(&u["bytes-in"]),
                bytes_out: number(&u["bytes-out"]),
                ..Default::default()
            })
            .collect();
        for session in &active {
            let name = session["user"].as_str().unwrap_or_default();
            if let Some(row) = rows.iter_mut().find(|r| r.username == name) {
                row.online = true;
                row.address = session["address"].as_str().unwrap_or_default().to_string();
                row.mac = session["mac-address"].as_str().unwrap_or_default().to_string();
                row.session_seconds = parse_duration(session["uptime"].as_str().unwrap_or_default());
                // The router adds a session to the login's own uptime only when it ends, so while
                // the guest is online the time used is that total plus the running session.
                row.used_seconds += row.session_seconds;
                // Bytes follow the same rule: the login only gets them when the session ends.
                row.bytes_in += number(&session["bytes-in"]);
                row.bytes_out += number(&session["bytes-out"]);
                row.session_ids.push(session[".id"].as_str().unwrap_or_default().to_string());
            }
        }
        Ok(rows)
    }

    /// Disconnects the login's live sessions, then deletes the login.
    pub async fn clear(&self, row: &LoginRow) -> Result<(), String> {
        for id in &row.session_ids {
            self.remove("ip/hotspot/active", id).await?;
        }
        self.remove("ip/hotspot/user", &row.id).await
    }
}

#[cfg(test)]
mod tests {
    use super::{label_of, parse_duration, routeros_duration, until_of};

    #[test]
    fn reads_the_guest_name() {
        assert_eq!(label_of("PELITA until=1765300000 Rina Kusuma", "PLT-A"), "Rina Kusuma");
        assert_eq!(label_of("PELITA until=5 PLT-A", "PLT-A"), "");
        assert_eq!(label_of("PELITA PLT-A", "PLT-A"), "");
    }

    #[test]
    fn parses_routeros_time() {
        assert_eq!(parse_duration("1w2d3h4m5s"), 604_800 + 2 * 86_400 + 3 * 3_600 + 4 * 60 + 5);
        assert_eq!(parse_duration("9h30m"), 9 * 3600 + 1800);
        assert_eq!(parse_duration("0s"), 0);
        assert_eq!(parse_duration(""), 0);
    }

    #[test]
    fn reads_only_our_expiry_stamp() {
        assert_eq!(until_of("PELITA until=1765300000 Rina Kusuma"), Some(1_765_300_000));
        assert_eq!(until_of("PELITA Rina"), None);
        assert_eq!(until_of("WiFi Voucher Manager until=5"), None);
    }

    #[test]
    fn durations() {
        assert_eq!(routeros_duration(3600), "1h");
        assert_eq!(routeros_duration(9 * 3600), "9h");
        assert_eq!(routeros_duration(9 * 3600 + 30 * 60), "9h30m");
        assert_eq!(routeros_duration(26 * 3600), "1d2h");
        assert_eq!(routeros_duration(10), "1m");
    }
}
