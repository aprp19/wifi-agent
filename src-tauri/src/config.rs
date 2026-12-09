//! Settings the operator edits in the window. The plain ones live in `settings.json` in the app's
//! config folder; the two secrets (the backend's agent key and the router's password) live in
//! Windows Credential Manager, never in a file.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const SERVICE: &str = "pelita-wifi-agent";

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Settings {
    /// The backend's address, without the `/api/v1` part: `https://api.example.com`.
    pub backend_url: String,
    pub router_host: String,
    pub router_port: u16,
    pub router_https: bool,
    /// A router's own certificate is usually self-signed: allow it, for the router only.
    pub router_accept_invalid_cert: bool,
    pub router_user: String,
    /// Hotspot user profile new logins get.
    pub hotspot_profile: String,
    pub poll_seconds: u64,
    /// Off: the agent still lists and makes manual logins, but does not take paid ones.
    pub auto_provision: bool,
    /// Kick and delete logins once their booking is over (plus the grace). Alerts stay on.
    pub auto_cleanup: bool,
    /// Minutes a guest may stay connected after the booked end before they are removed.
    pub grace_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            backend_url: String::new(),
            router_host: "10.10.6.100".into(),
            router_port: 80,
            router_https: false,
            router_accept_invalid_cert: true,
            router_user: String::new(),
            hotspot_profile: "default".into(),
            poll_seconds: 5,
            auto_provision: true,
            auto_cleanup: true,
            grace_minutes: 30,
        }
    }
}

impl Settings {
    pub fn load(dir: &PathBuf) -> Self {
        std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &PathBuf) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("settings.json"), text).map_err(|e| e.to_string())
    }

    /// Fixes what the form may have left odd, and says what is wrong.
    pub fn clean(&mut self) -> Result<(), String> {
        self.backend_url = self.backend_url.trim().trim_end_matches('/').to_string();
        self.router_host = self.router_host.trim().to_string();
        self.router_user = self.router_user.trim().to_string();
        self.hotspot_profile = self.hotspot_profile.trim().to_string();
        if self.hotspot_profile.is_empty() {
            self.hotspot_profile = "default".into();
        }
        if !self.backend_url.is_empty()
            && !(self.backend_url.starts_with("http://") || self.backend_url.starts_with("https://"))
        {
            return Err("Backend URL must start with http:// or https://".into());
        }
        if self.router_host.is_empty() || self.router_host.contains('/') || self.router_host.contains(' ') {
            return Err("Router address must be an IP or a host name, like 10.10.6.100".into());
        }
        if self.router_port == 0 {
            return Err("Router port must be 1-65535".into());
        }
        self.poll_seconds = self.poll_seconds.clamp(2, 300);
        self.grace_minutes = self.grace_minutes.min(240);
        Ok(())
    }

    pub fn router_base(&self) -> String {
        let scheme = if self.router_https { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.router_host, self.router_port)
    }
}

#[derive(Clone, Default)]
pub struct Secrets {
    pub agent_key: String,
    pub router_password: String,
}

fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())
}

fn read(name: &str) -> String {
    entry(name).and_then(|e| e.get_password().map_err(|e| e.to_string())).unwrap_or_default()
}

fn write(name: &str, value: &str) -> Result<(), String> {
    let e = entry(name)?;
    if value.is_empty() {
        let _ = e.delete_credential();
        return Ok(());
    }
    e.set_password(value).map_err(|e| e.to_string())
}

impl Secrets {
    pub fn load() -> Self {
        Self { agent_key: read("agent_key"), router_password: read("router_password") }
    }

    pub fn save(&self) -> Result<(), String> {
        write("agent_key", &self.agent_key)?;
        write("router_password", &self.router_password)
    }
}
