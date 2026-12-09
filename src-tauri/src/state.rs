//! What the worker and the window share: settings, secrets, health and a short log.

use crate::config::{Secrets, Settings};
use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

const KEEP_LINES: usize = 300;

#[derive(Clone, Serialize, Default)]
pub struct Health {
    /// "unknown", "ok" or "error" for each side.
    pub backend: String,
    pub backend_message: String,
    pub router: String,
    pub router_message: String,
    pub last_poll_ms: Option<u64>,
    pub made: u32,
    pub failed: u32,
}

#[derive(Clone, Serialize)]
pub struct LogLine {
    pub ts: u64,
    /// "info", "ok", "warn" or "error".
    pub level: String,
    pub text: String,
}

pub struct AppState {
    pub dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub secrets: Mutex<Secrets>,
    pub health: Mutex<Health>,
    pub logs: Mutex<VecDeque<LogLine>>,
    /// Logins already warned about for staying past their booking, so the alert comes once.
    pub overstay_warned: Mutex<HashSet<String>>,
    /// Wakes the worker now instead of at its next tick.
    pub wake: Notify,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl AppState {
    pub fn new(dir: PathBuf) -> Self {
        let health = Health { backend: "unknown".into(), router: "unknown".into(), ..Default::default() };
        Self {
            settings: Mutex::new(Settings::load(&dir)),
            secrets: Mutex::new(Secrets::load()),
            dir,
            health: Mutex::new(health),
            logs: Mutex::new(VecDeque::new()),
            overstay_warned: Mutex::new(HashSet::new()),
            wake: Notify::new(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    pub fn secrets(&self) -> Secrets {
        self.secrets.lock().unwrap().clone()
    }

    /// True when there is enough to talk to both sides.
    pub fn configured(&self) -> bool {
        let (s, k) = (self.settings(), self.secrets());
        !s.backend_url.is_empty() && !k.agent_key.is_empty() && !s.router_user.is_empty() && !k.router_password.is_empty()
    }

    /// Notes a line in memory and in `agent.log`, and tells the window. Never pass a password.
    pub fn log(&self, app: &AppHandle, level: &str, text: impl Into<String>) {
        let line = LogLine { ts: now_ms(), level: level.into(), text: text.into() };
        {
            let mut logs = self.logs.lock().unwrap();
            if logs.len() >= KEEP_LINES {
                logs.pop_front();
            }
            logs.push_back(line.clone());
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join("agent.log")) {
            let _ = writeln!(file, "{} [{}] {}", line.ts, line.level, line.text);
        }
        let _ = app.emit("agent-log", line);
    }

    pub fn update_health(&self, app: &AppHandle, f: impl FnOnce(&mut Health)) {
        let snapshot = {
            let mut h = self.health.lock().unwrap();
            f(&mut h);
            h.clone()
        };
        let _ = app.emit("agent-health", snapshot);
    }
}
