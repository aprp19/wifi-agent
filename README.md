# Pelita WiFi Agent

A Windows tray app (Tauri: Rust + React) for the PC on the coworking LAN, next to the MikroTik
router. It turns a paid booking into a Wi-Fi login, shows who is connected, and cleans up logins
when the booking is over. It only calls out: the backend never needs to reach the router.

## What it does

- **Makes a Wi-Fi login for every paid booking, automatically.** When an order is paid (QRIS, or a
  booking paid with a subscription) the backend queues a login. The agent picks it up within a few
  seconds, creates the hotspot user on the router, and reports back. The customer then sees the
  username and password on their order page.
- **Sizes the login to the booking.** `limit-uptime` runs from the first session's start to the last
  session's end, gaps included (08-12 + 13-17 = 9h).
- **Makes logins by hand.** Find a guest by name, phone or order code for a given day, or make one for
  nobody with a chosen duration. Walk-ins do not get an automatic login, so this is their route.
- **Shows who is connected.** The Connected panel reads the router every 10 seconds: guest name,
  online or not, IP, time used against the limit, data used and when the booking ends.
- **Warns about overstays.** A guest still connected after their booked end triggers one Windows
  notification and an Activity entry.
- **Cleans up.** After the booking ends plus a grace period (30 minutes by default) the agent
  disconnects the guest and deletes the login. This can be turned off, and it only touches logins
  the agent made.
- **Keeps going on its own.** Retries a login the router did not take (with backoff), treats a
  repeat of one it already made as done, runs at Windows start, and sits in the tray.

## How it works

    paid order -> backend writes a pending row in transaction.wifi_vouchers (with valid_until)
    agent POST /api/v1/agent/wifi/claim    every few seconds, X-Agent-Key header
    agent PUT  http://<router>/rest/ip/hotspot/user   name, password, profile, limit-uptime,
                                                      comment "PELITA until=<unix> <guest>"
    agent POST /api/v1/agent/wifi/:uid/result          backend marks it provisioned
    order page shows the name and password once it is provisioned

The expiry is stamped on the router in the login's comment, so cleanup needs no database of its own
and survives restarts and PC changes. Logins without the stamp (made before it existed, or by
anyone else) are never removed.

## The window

Frameless glass window in the Pelita colours, hidden until you press **Ctrl+Space** or click the
tray icon. Closing it hides it to the tray; Esc closes a panel, then the window.

| Where | What |
| --- | --- |
| Home | Search guests, pick a day, make a login (or another one); make one without a booking |
| Connected (radio icon) | Who is on the Wi-Fi now, time and data used, overstays |
| Activity (list icon) | Log of logins made, failures, overstays and removals |
| Settings (gear icon) | Backend, router, agent options and window options |
| Tray menu | Open, check now, Settings, Start with Windows, Exit |

Settings: backend address and agent key; router IP, port, HTTPS (with self-signed certificate
option), user, password and hotspot profile; make logins automatically; remove logins after the
booking and the grace minutes; how often to check; always on top; hide when clicking outside; start
with Windows. Each side has a Test button. The router password and agent key are kept in Windows
Credential Manager, never in a file.

Run at Windows start turns on the first time an installed copy starts (not in `tauri dev`). It then
starts hidden, and opens its window only if Settings are still empty. Switching it off is remembered.

## Set up

1. Backend `.env`: `WIFI_AGENT_KEY` (32+ characters, `openssl rand -hex 32`), then
   `go run ./cmd/migrate` and restart. Without the key the agent API is off.
2. Router: the `www` (or `www-ssl`) service in `/ip service` must be on and reachable from this PC,
   and the user needs the `write` and `rest-api` policies. RouterOS 7.1 or newer.
3. Install the agent, open Settings, fill in both sides, use the Test buttons, then Save.

## Build

    npm install
    npm run tauri dev        # development
    npm run tauri build      # installer in src-tauri/target/release/bundle/nsis/

The installer is unsigned, so Windows SmartScreen may warn on first run. Automatic updates stay off
until a signing key and update server are added to `tauri.conf.json`.

## Limits

- One agent PC is expected. Two agents are safe (a login is leased to one at a time) but not needed.
- It does not charge for overstays; it only alerts and, if enabled, removes the login.
- Names in the Connected panel come from today's bookings; older logins show their username.
