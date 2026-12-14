import { invoke } from "@tauri-apps/api/core";

export interface Settings {
  backend_url: string;
  router_host: string;
  router_port: number;
  router_https: boolean;
  router_accept_invalid_cert: boolean;
  router_user: string;
  hotspot_profile: string;
  poll_seconds: number;
  auto_provision: boolean;
  auto_cleanup: boolean;
  grace_minutes: number;
}
export type SettingsView = Settings & { agent_key_set: boolean; router_password_set: boolean };
export type SettingsInput = Settings & { agent_key: string; router_password: string };

export interface Health {
  backend: "unknown" | "ok" | "error";
  backend_message: string;
  router: "unknown" | "ok" | "error";
  router_message: string;
  last_poll_ms: number | null;
  made: number;
  failed: number;
}
export interface LogLine {
  ts: number;
  level: "info" | "ok" | "warn" | "error";
  text: string;
}

export interface Voucher {
  uid: string;
  username: string;
  password: string;
  status: string;
  source: string;
  last_error: string;
}
export interface OrderLine {
  code: string;
  customer: string;
  phone: string;
  service: string;
  source: string;
  sessions: { name: string; start_at: string; end_at: string }[];
  vouchers: Voucher[];
}
export interface MadeLogin {
  username: string;
  password: string;
  limit_uptime_seconds: number;
  on_router: boolean;
  error: string | null;
}

export interface LoginRow {
  id: string;
  username: string;
  /** Who it was made for, from the router comment; may be empty. */
  label: string;
  /** Unix seconds the booking ends; null for logins made before the agent stamped them. */
  until: number | null;
  limit_seconds: number;
  used_seconds: number;
  bytes_in: number;
  bytes_out: number;
  online: boolean;
  address: string;
  mac: string;
  session_seconds: number;
}

export const api = {
  getLive: () => invoke<LoginRow[]>("get_live"),
  getSettings: () => invoke<SettingsView>("get_settings"),
  saveSettings: (input: SettingsInput) => invoke<void>("save_settings", { input }),
  testRouter: (input: SettingsInput) => invoke<string>("test_router", { input }),
  testBackend: (input: SettingsInput) => invoke<string>("test_backend", { input }),
  getHealth: () => invoke<Health>("get_health"),
  getLogs: () => invoke<LogLine[]>("get_logs"),
  isConfigured: () => invoke<boolean>("is_configured"),
  pollNow: () => invoke<void>("poll_now"),
  findOrders: (date: string, q: string) => invoke<OrderLine[]>("find_orders", { date, q }),
  makeLogin: (paymentCode: string, label: string, minutes: number) =>
    invoke<MadeLogin>("make_login", { paymentCode, label, minutes }),
};

/** Tauri rejects with a plain string. */
export const reason = (e: unknown) =>
  typeof e === "string" ? e : e instanceof Error ? e.message : "Something went wrong";

export function duration(seconds: number): string {
  const m = Math.round(seconds / 60);
  const h = Math.floor(m / 60);
  const r = m % 60;
  return h > 0 ? (r > 0 ? `${h} h ${r} min` : `${h} h`) : `${r} min`;
}
