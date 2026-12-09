mod backend;
mod config;
mod mikrotik;
mod state;
mod worker;

use backend::{Backend, OrderLine};
use config::{Secrets, Settings};
use serde::{Deserialize, Serialize};
use state::{AppState, Health, LogLine};
use std::sync::Arc;
use tauri::{
    AppHandle, Emitter, Manager, State, WindowEvent, Wry,
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_window_state::StateFlags;

type Shared<'a> = State<'a, Arc<AppState>>;

struct AutostartItem(CheckMenuItem<Wry>);
struct ShortcutOk(bool);
struct UpdatesOn(bool);

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = app.emit("launcher-shown", ());
    }
}

fn toggle_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let in_front = window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false);
    if in_front {
        // The page plays the closing animation, then hides the window.
        let _ = app.emit("launcher-hide", ());
    } else {
        show_main(app);
    }
}

// ---- commands --------------------------------------------------------------------------------

/// The settings as the form shows them. Secrets are never sent back: only whether they are set.
#[derive(Serialize)]
struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    agent_key_set: bool,
    router_password_set: bool,
}

#[tauri::command]
fn get_settings(st: Shared) -> SettingsView {
    let secrets = st.secrets();
    SettingsView {
        settings: st.settings(),
        agent_key_set: !secrets.agent_key.is_empty(),
        router_password_set: !secrets.router_password.is_empty(),
    }
}

#[derive(Deserialize)]
struct SettingsInput {
    #[serde(flatten)]
    settings: Settings,
    /// Empty keeps the stored one.
    agent_key: String,
    router_password: String,
}

#[tauri::command]
fn save_settings(st: Shared, input: SettingsInput) -> Result<(), String> {
    let mut settings = input.settings;
    settings.clean()?;
    let mut secrets = st.secrets();
    if !input.agent_key.trim().is_empty() {
        secrets.agent_key = input.agent_key.trim().to_string();
    }
    if !input.router_password.is_empty() {
        secrets.router_password = input.router_password;
    }
    secrets.save()?;
    settings.save(&st.dir)?;
    *st.settings.lock().unwrap() = settings;
    *st.secrets.lock().unwrap() = Secrets { ..secrets };
    st.wake.notify_one();
    Ok(())
}

/// Tries the form's values (not the saved ones) against the router.
#[tauri::command]
async fn test_router(app: AppHandle, st: Shared<'_>, input: SettingsInput) -> Result<String, String> {
    let mut settings = input.settings;
    settings.clean()?;
    let password = if input.router_password.is_empty() { st.secrets().router_password } else { input.router_password };
    let result = mikrotik::Router::new(&settings, &password)?.ping().await;
    // What the test found is what the dot shows.
    st.update_health(&app, |h| match &result {
        Ok(_) => {
            h.router = "ok".into();
            h.router_message.clear();
        }
        Err(e) => {
            h.router = "error".into();
            h.router_message = e.clone();
        }
    });
    result
}

/// Tries the form's values against the backend by listing today's orders.
#[tauri::command]
async fn test_backend(app: AppHandle, st: Shared<'_>, input: SettingsInput) -> Result<String, String> {
    let mut settings = input.settings;
    settings.clean()?;
    let key = if input.agent_key.trim().is_empty() { st.secrets().agent_key } else { input.agent_key.trim().to_string() };
    let result = Backend::new(&settings, &key)?.orders("", "").await;
    st.update_health(&app, |h| match &result {
        Ok(_) => {
            h.backend = "ok".into();
            h.backend_message.clear();
        }
        Err(e) => {
            h.backend = "error".into();
            h.backend_message = e.clone();
        }
    });
    result.map(|orders| format!("Connected. {} paid order(s) today.", orders.len()))
}

#[tauri::command]
fn get_health(st: Shared) -> Health {
    st.health.lock().unwrap().clone()
}

#[tauri::command]
fn get_logs(st: Shared) -> Vec<LogLine> {
    st.logs.lock().unwrap().iter().cloned().collect()
}

#[tauri::command]
fn is_configured(st: Shared) -> bool {
    st.configured()
}

#[tauri::command]
fn poll_now(st: Shared) {
    st.wake.notify_one();
}

fn backend_of(st: &AppState) -> Result<Backend, String> {
    Backend::new(&st.settings(), &st.secrets().agent_key)
}

/// Paid orders of a day (`YYYY-MM-DD`, empty = today), narrowed by a name, phone or order code.
#[tauri::command]
async fn find_orders(st: Shared<'_>, date: String, q: String) -> Result<Vec<OrderLine>, String> {
    backend_of(&st)?.orders(date.trim(), q.trim()).await
}

#[derive(Serialize)]
struct MadeLogin {
    username: String,
    password: String,
    limit_uptime_seconds: u64,
    /// False when the router could not take it now: the backend keeps it and the agent retries.
    on_router: bool,
    error: Option<String>,
}

/// Makes a login by hand: for an order (sized from its sessions), or for nobody for `minutes`.
#[tauri::command]
async fn make_login(app: AppHandle, st: Shared<'_>, payment_code: String, label: String, minutes: u32) -> Result<MadeLogin, String> {
    let backend = backend_of(&st)?;
    let (settings, secrets) = (st.settings(), st.secrets());
    let router = mikrotik::Router::new(&settings, &secrets.router_password)?;
    let job = backend.create(payment_code.trim(), label.trim(), minutes).await?;
    let outcome = worker::provision(&app, &st, &backend, &router, &job).await;
    Ok(MadeLogin {
        username: job.username,
        password: job.password,
        limit_uptime_seconds: job.limit_uptime_seconds,
        on_router: outcome.is_ok(),
        error: outcome.err(),
    })
}

#[tauri::command]
fn shortcut_available(state: State<ShortcutOk>) -> bool {
    state.0
}

#[tauri::command]
fn updates_configured(state: State<UpdatesOn>) -> bool {
    state.0
}

/// The logins the agent made, with who is on each now. Read straight from the router.
#[tauri::command]
async fn get_live(st: Shared<'_>) -> Result<Vec<mikrotik::LoginRow>, String> {
    let router = mikrotik::Router::new(&st.settings(), &st.secrets().router_password)?;
    router.logins().await
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    let result = if enabled { manager.enable() } else { manager.disable() };
    let actual = manager.is_enabled().unwrap_or(false);
    let _ = app.state::<AutostartItem>().0.set_checked(actual);
    let _ = app.emit("autostart-changed", actual);
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_autostart(&app, enabled)
}

// ---- app -------------------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First plugin: a second launch just shows the running agent.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        toggle_main(app);
                    }
                })
                .build(),
        )
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            test_router,
            test_backend,
            get_health,
            get_logs,
            is_configured,
            poll_now,
            find_orders,
            make_login,
            get_live,
            get_autostart,
            set_autostart,
            shortcut_available,
            updates_configured
        ])
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            let _ = std::fs::create_dir_all(&dir);
            let st = Arc::new(AppState::new(dir));
            app.manage(st.clone());

            // Updates stay off until a signing key and server are in tauri.conf.json.
            let updates = app.config().plugins.0.contains_key("updater");
            if updates {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            app.manage(UpdatesOn(updates));

            // Another program may own the shortcut; the tray still works then.
            let toggle = Shortcut::new(Some(Modifiers::CONTROL), Code::Space);
            app.manage(ShortcutOk(app.global_shortcut().register(toggle).is_ok()));

            // First start of an installed copy: run at Windows start from now on. Later the user's
            // own choice (Settings or the tray menu) stands, so this happens only once. Not in dev:
            // that would register the debug build.
            let marker = st.dir.join("autostart-initialised");
            if !marker.exists() {
                if !cfg!(debug_assertions) {
                    if let Err(error) = app.autolaunch().enable() {
                        eprintln!("autostart: {error}");
                    }
                }
                let _ = std::fs::write(&marker, "");
            }

            // Set the window's icon in code too, so the taskbar and Alt+Tab always show the Pelita
            // logo (in dev mode and after a restore), not only what the exe embeds.
            if let (Some(window), Some(icon)) = (app.get_webview_window("main"), app.default_window_icon()) {
                let _ = window.set_icon(icon.clone());
            }

            let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
            let autostart = CheckMenuItem::with_id(
                app,
                "autostart",
                "Start with Windows",
                true,
                app.autolaunch().is_enabled().unwrap_or(false),
                None::<&str>,
            )?;
            let menu = Menu::with_items(
                app,
                &[
                    &item("open", "Open Pelita WiFi Agent")?,
                    &item("poll", "Check for new logins now")?,
                    &item("settings", "Settings")?,
                    &autostart,
                    &item("exit", "Exit")?,
                ],
            )?;
            app.manage(AutostartItem(autostart));

            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("missing app icon").clone())
                .tooltip("Pelita WiFi Agent")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "poll" => app.state::<Arc<AppState>>().wake.notify_one(),
                    "settings" => {
                        show_main(app);
                        let _ = app.emit("tray-settings", ());
                    }
                    "autostart" => {
                        let enabled = !app.autolaunch().is_enabled().unwrap_or(false);
                        if let Err(error) = apply_autostart(app, enabled) {
                            eprintln!("autostart: {error}");
                        }
                    }
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;

            // Shown on first run (nothing to connect to yet) and when started by hand; a start
            // with Windows (`--hidden`) stays in the tray.
            let hidden = std::env::args().any(|a| a == "--hidden");
            if !st.configured() || !hidden {
                show_main(app.handle());
            }
            st.log(app.handle(), "info", "Agent started");
            tauri::async_runtime::spawn(worker::run(app.handle().clone(), st));
            Ok(())
        })
        // Closing (Alt+F4) hides to the tray: the agent keeps working.
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.app_handle().emit("launcher-hide", ());
            }
            // Minimizing (the header button, Win+Down, a click on the taskbar button) goes to the
            // tray instead of leaving a taskbar entry: the agent lives there.
            WindowEvent::Resized(_) if window.is_minimized().unwrap_or(false) => {
                let _ = window.hide();
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
