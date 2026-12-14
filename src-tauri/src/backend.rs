//! The coworking backend's agent API. Every call goes out from here; the backend never calls in.

use crate::config::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Job {
    pub uid: String,
    pub username: String,
    pub password: String,
    pub limit_uptime_seconds: u64,
    pub comment: String,
    /// The booking's end as unix seconds; 0 when the backend does not know it.
    #[serde(default)]
    pub valid_until: i64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Session {
    pub name: String,
    pub start_at: String,
    pub end_at: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct VoucherLine {
    pub uid: String,
    pub username: String,
    pub password: String,
    pub status: String,
    pub source: String,
    #[serde(default)]
    pub last_error: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OrderLine {
    pub code: String,
    pub customer: String,
    pub phone: String,
    pub service: String,
    pub source: String,
    pub sessions: Vec<Session>,
    pub vouchers: Vec<VoucherLine>,
}

pub struct Backend {
    http: reqwest::Client,
    base: String,
    key: String,
}

/// A list from the backend. An empty one may arrive as `null`, which is not an error.
fn list<T: serde::de::DeserializeOwned>(data: Value) -> Result<Vec<T>, String> {
    if data.is_null() {
        return Ok(Vec::new());
    }
    serde_json::from_value(data).map_err(|e| format!("Unexpected answer from backend: {e}"))
}

impl Backend {
    pub fn new(s: &Settings, key: &str) -> Result<Self, String> {
        if s.backend_url.is_empty() {
            return Err("Backend URL is not set".into());
        }
        if key.is_empty() {
            return Err("Agent key is not set".into());
        }
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, base: format!("{}/api/v1/agent/wifi", s.backend_url), key: key.to_string() })
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> Result<Value, String> {
        let res = req.header("X-Agent-Key", &self.key).send().await.map_err(|e| {
            if e.is_timeout() {
                "Backend did not answer in time".to_string()
            } else if e.is_connect() {
                "Could not connect to the backend. Check the URL and your internet.".to_string()
            } else {
                format!("Backend request failed: {e}")
            }
        })?;
        let status = res.status();
        let body: Value = res.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(body["data"].clone());
        }
        let reason = body["errors"]["details"]["reason"].as_str().unwrap_or("");
        Err(match status.as_u16() {
            401 => "Backend refused the agent key (401). Check the key in Settings.".into(),
            404 if reason.is_empty() => "Backend has no Wi-Fi agent API here (404). Check the URL.".into(),
            code => format!("Backend answered {code} {reason}").trim().to_string(),
        })
    }

    /// Takes the logins that wait to be made on the router.
    pub async fn claim(&self) -> Result<Vec<Job>, String> {
        let data = self.send(self.http.post(format!("{}/claim", self.base))).await?;
        list(data)
    }

    pub async fn report(&self, uid: &str, result: Result<&str, &str>) -> Result<(), String> {
        let body = match result {
            Ok(router_id) => json!({ "ok": true, "router_id": router_id }),
            Err(error) => json!({ "ok": false, "error": error }),
        };
        self.send(self.http.post(format!("{}/{uid}/result", self.base)).json(&body)).await.map(|_| ())
    }

    pub async fn orders(&self, date: &str, q: &str) -> Result<Vec<OrderLine>, String> {
        let data = self
            .send(self.http.get(format!("{}/orders", self.base)).query(&[("date", date), ("q", q)]))
            .await?;
        list(data)
    }

    /// Asks for a login by hand. It comes back already claimed for this agent.
    pub async fn create(&self, payment_code: &str, label: &str, minutes: u32) -> Result<Job, String> {
        let body = json!({ "payment_code": payment_code, "label": label, "minutes": minutes });
        let data = self.send(self.http.post(format!("{}/vouchers", self.base)).json(&body)).await?;
        serde_json::from_value(data).map_err(|e| format!("Unexpected answer from backend: {e}"))
    }
}
