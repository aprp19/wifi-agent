import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { api, reason, type SettingsInput } from "../api";
import { useTauriEvent } from "../hooks/useTauriEvent";
import type { Updater } from "../hooks/useUpdater";

/** Only what lives in this window; the connection settings live in Rust. */
export interface Prefs {
  alwaysOnTop: boolean;
  autoHide: boolean;
}

interface Props {
  prefs: Prefs;
  updater: Updater;
  onPrefs: (prefs: Prefs) => void;
  onError: (error: unknown) => void;
  onSaved: () => void;
  onClose: () => void;
}

const blank: SettingsInput = {
  backend_url: "",
  router_host: "10.10.6.100",
  router_port: 80,
  router_https: false,
  router_accept_invalid_cert: true,
  router_user: "",
  hotspot_profile: "default",
  poll_seconds: 5,
  auto_provision: true,
  auto_cleanup: true,
  grace_minutes: 30,
  agent_key: "",
  router_password: "",
};

function Toggle({ label, checked, onChange }: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="option">
      {label}
      <input type="checkbox" role="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="option field">
      <span>{label}</span>
      {children}
    </label>
  );
}

export default function SettingsPanel({ prefs, updater, onPrefs, onError, onSaved, onClose }: Props) {
  const [f, setF] = useState<SettingsInput>(blank);
  const [keySet, setKeySet] = useState(false);
  const [passSet, setPassSet] = useState(false);
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const [autostart, setAutostart] = useState(false);
  const [shortcutOk, setShortcutOk] = useState(true);
  const [version, setVersion] = useState("");

  useEffect(() => {
    api.getSettings().then(({ agent_key_set, router_password_set, ...s }) => {
      setF({ ...s, agent_key: "", router_password: "" });
      setKeySet(agent_key_set);
      setPassSet(router_password_set);
    }, onError);
    invoke<boolean>("get_autostart").then(setAutostart, onError);
    invoke<boolean>("shortcut_available").then(setShortcutOk, onError);
    getVersion().then(setVersion, onError);
  }, []);
  // Rust reports the real state after any change, including from the tray menu.
  useTauriEvent<boolean>("autostart-changed", setAutostart);

  const set = <K extends keyof SettingsInput>(k: K, v: SettingsInput[K]) => setF((p) => ({ ...p, [k]: v }));
  const run = (fn: () => Promise<string | void>) => async () => {
    setNote(null);
    try {
      setNote({ ok: true, text: (await fn()) || "Saved." });
    } catch (e) {
      setNote({ ok: false, text: reason(e) });
    }
  };

  return (
    <aside>
      <div className="panel-head">
        <h2>Settings</h2>
        <button className="ghost" aria-label="Close" onClick={onClose}>
          <X />
        </button>
      </div>

      <h3>Backend</h3>
      <div className="group">
        <Field label="Address">
          <input className="plain" placeholder="https://api.example.com" value={f.backend_url} onChange={(e) => set("backend_url", e.target.value)} />
        </Field>
        <Field label={keySet ? "Agent key (saved)" : "Agent key"}>
          <input className="plain" type="password" autoComplete="off" placeholder={keySet ? "Leave empty to keep" : ""} value={f.agent_key} onChange={(e) => set("agent_key", e.target.value)} />
        </Field>
        <div className="option">
          <span className="muted">Check the address and key</span>
          <button onClick={run(() => api.testBackend(f))}>Test</button>
        </div>
      </div>

      <h3>MikroTik router</h3>
      <div className="group">
        <Field label="IP address">
          <input className="plain" value={f.router_host} onChange={(e) => set("router_host", e.target.value)} />
        </Field>
        <Field label="Port">
          <input className="plain narrow" type="number" value={f.router_port} onChange={(e) => set("router_port", Number(e.target.value))} />
        </Field>
        <Toggle label="Use HTTPS" checked={f.router_https} onChange={(on) => set("router_https", on)} />
        {f.router_https && (
          <Toggle label="Accept self-signed certificate" checked={f.router_accept_invalid_cert} onChange={(on) => set("router_accept_invalid_cert", on)} />
        )}
        <Field label="User">
          <input className="plain" autoComplete="off" value={f.router_user} onChange={(e) => set("router_user", e.target.value)} />
        </Field>
        <Field label={passSet ? "Password (saved)" : "Password"}>
          <input className="plain" type="password" autoComplete="off" placeholder={passSet ? "Leave empty to keep" : ""} value={f.router_password} onChange={(e) => set("router_password", e.target.value)} />
        </Field>
        <Field label="Hotspot profile">
          <input className="plain" value={f.hotspot_profile} onChange={(e) => set("hotspot_profile", e.target.value)} />
        </Field>
        <div className="option">
          <span className="muted">Reads the router&apos;s identity</span>
          <button onClick={run(() => api.testRouter(f))}>Test</button>
        </div>
      </div>

      <h3>Agent</h3>
      <div className="group">
        <Toggle label="Make logins for paid bookings" checked={f.auto_provision} onChange={(on) => set("auto_provision", on)} />
        <Toggle label="Remove logins after the booking" checked={f.auto_cleanup} onChange={(on) => set("auto_cleanup", on)} />
        <Field label="Grace (minutes)">
          <input className="plain narrow" type="number" min={0} max={240} value={f.grace_minutes} onChange={(e) => set("grace_minutes", Number(e.target.value))} />
        </Field>
        <Field label="Check every (s)">
          <input className="plain narrow" type="number" min={2} max={300} value={f.poll_seconds} onChange={(e) => set("poll_seconds", Number(e.target.value))} />
        </Field>
      </div>

      <h3>Window</h3>
      <div className="group">
        <Toggle label="Always on top" checked={prefs.alwaysOnTop} onChange={(alwaysOnTop) => onPrefs({ ...prefs, alwaysOnTop })} />
        <Toggle label="Hide when clicking outside" checked={prefs.autoHide} onChange={(autoHide) => onPrefs({ ...prefs, autoHide })} />
        <Toggle label="Start with Windows" checked={autostart} onChange={(enabled) => void invoke("set_autostart", { enabled }).catch(onError)} />
      </div>
      <p className="muted">
        {shortcutOk ? "Press Ctrl + Space anywhere to show or hide the agent." : "Ctrl + Space is taken by another program. Use the tray icon."}
      </p>
      <div className="group">
        <div className="option">
          <span>Version {version}</span>
          {updater.configured && (
            <button disabled={updater.busy} onClick={updater.run}>
              {updater.update ? "Install and restart" : "Check for updates"}
            </button>
          )}
        </div>
      </div>
      <p className="muted">{updater.message}</p>

      <div className="save">
        <span className={note?.ok ? "note" : "note bad"}>{note?.text}</span>
        <button
          className="primary"
          onClick={run(async () => {
            await api.saveSettings(f);
            setKeySet(keySet || f.agent_key !== "");
            setPassSet(passSet || f.router_password !== "");
            setF((p) => ({ ...p, agent_key: "", router_password: "" }));
            onSaved();
          })}
        >
          Save
        </button>
      </div>
    </aside>
  );
}
