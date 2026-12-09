# Pelita WiFi Agent

Tauri tray app (Rust + React) that runs on a PC on the coworking LAN. It makes MikroTik hotspot
logins for paid bookings. It only calls out: the backend never needs to reach the router.

    Midtrans/cash/plan pays -> backend writes a pending row in transaction.wifi_vouchers
    agent POST /api/v1/agent/wifi/claim  (every few seconds, X-Agent-Key)
    agent PUT  http://<router>/rest/ip/hotspot/user   (name, password, profile, limit-uptime)
    agent POST /api/v1/agent/wifi/:uid/result        -> backend marks it provisioned
    customer's order page shows the name and password once it is provisioned

`limit-uptime` is the first session's start to the last session's end, so the gap between two
sessions counts (08-12 + 13-17 = 9h).

## Run

    npm install
    npm run tauri dev        # development
    npm run tauri build      # installer in src-tauri/target/release/bundle/nsis/

## Set up

1. Backend `.env`: `WIFI_AGENT_KEY=$(openssl rand -hex 32)`, then `go run ./cmd/migrate` and restart.
2. Router: `/ip service` must have `www` (or `www-ssl`) enabled and reachable from this PC; the user
   needs `write` and `api`/`rest-api` policies.
3. In the app's Settings: backend URL, the same agent key, router IP/port/user/password. Use the
   Test buttons, then Save. The router password and agent key go to Windows Credential Manager.

## Window

Same shell as the Nuha Desktop widget: frameless acrylic window, hidden until Ctrl+Space or the tray
icon, closes to the tray, optional always-on-top and hide-on-blur, Windows toasts when a login is
made or fails. Header buttons open Activity (log) and Settings; Esc closes a panel, then the window.

Run at Windows start is turned on the first time an installed copy starts (not in `tauri dev`). It
starts hidden in the tray, and only opens its window if Settings are still empty. Turn it off in
Settings or the tray menu; that choice is kept.

## Home screen

Lists the day's paid orders (search by name, phone or order code) and makes a login for one, or for
nobody with a chosen duration. Use it for walk-ins, which do not get one automatically.
