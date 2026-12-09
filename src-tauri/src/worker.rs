//! The loop that takes paid logins from the backend and makes them on the router.

use crate::backend::{Backend, Job};
use crate::mikrotik::{Login, Router};
use crate::state::{AppState, now_ms};
use std::sync::Arc;
use std::time::Duration;
use tauri::AppHandle;

/// Makes one login on the router and tells the backend how it went. A backend that cannot be
/// told is not an error for the guest: the login is on the router, and the next claim after the
/// lease finds it already there.
pub async fn provision(app: &AppHandle, st: &AppState, backend: &Backend, router: &Router, job: &Job) -> Result<(), String> {
    let login = Login {
        username: &job.username,
        password: &job.password,
        limit_uptime_seconds: job.limit_uptime_seconds,
        comment: &job.comment,
    };
    match router.create(&login).await {
        Ok(id) => {
            st.update_health(app, |h| {
                h.router = "ok".into();
                h.router_message.clear();
                h.made += 1;
            });
            st.log(app, "ok", format!("Made login {} ({} s allowed)", job.username, job.limit_uptime_seconds));
            if let Err(e) = backend.report(&job.uid, Ok(&id)).await {
                st.log(app, "error", format!("Login {} is on the router but the backend was not told: {e}", job.username));
            }
            Ok(())
        }
        Err(e) => {
            st.update_health(app, |h| {
                h.router = "error".into();
                h.router_message = e.clone();
                h.failed += 1;
            });
            st.log(app, "error", format!("Could not make login {}: {e}", job.username));
            let _ = backend.report(&job.uid, Err(&e)).await;
            Err(e)
        }
    }
}

async fn tick(app: &AppHandle, st: &AppState) {
    let (settings, secrets) = (st.settings(), st.secrets());
    // The backend is watched as soon as it is set up, whatever the router or the automatic
    // option say: its dot must show whether it is reachable. Logins are only taken when they
    // can be made, so nothing is leased and then left waiting.
    let backend = match Backend::new(&settings, &secrets.agent_key) {
        Ok(b) => b,
        Err(_) => return,
    };
    let router_ready = !settings.router_user.is_empty() && !secrets.router_password.is_empty();
    let polled = if settings.auto_provision && router_ready {
        backend.claim().await
    } else {
        backend.orders("", "").await.map(|_| Vec::new())
    };
    let jobs = match polled {
        Ok(jobs) => {
            st.update_health(app, |h| {
                if h.backend != "ok" {
                    h.backend = "ok".into();
                }
                h.backend_message.clear();
                h.last_poll_ms = Some(now_ms());
            });
            jobs
        }
        Err(e) => {
            let first = st.health.lock().unwrap().backend_message != e;
            st.update_health(app, |h| {
                h.backend = "error".into();
                h.backend_message = e.clone();
                h.last_poll_ms = Some(now_ms());
            });
            if first {
                st.log(app, "error", e);
            }
            return;
        }
    };
    if jobs.is_empty() {
        return;
    }
    let router = match Router::new(&settings, &secrets.router_password) {
        Ok(r) => r,
        Err(e) => {
            st.log(app, "error", e);
            return;
        }
    };
    for job in jobs {
        let _ = provision(app, st, &backend, &router, &job).await;
    }
}

/// Warns about guests still connected after their booking, and clears logins whose booking ended
/// longer ago than the grace. Only logins the agent made (stamped `until=`) are ever touched.
pub async fn sweep(app: &AppHandle, st: &AppState) {
    let (settings, secrets) = (st.settings(), st.secrets());
    if !st.configured() {
        return;
    }
    let Ok(router) = Router::new(&settings, &secrets.router_password) else {
        return;
    };
    let rows = match router.logins().await {
        Ok(rows) => rows,
        Err(e) => {
            st.update_health(app, |h| {
                h.router = "error".into();
                h.router_message = e;
            });
            return;
        }
    };
    st.update_health(app, |h| {
        h.router = "ok".into();
        h.router_message.clear();
    });
    let now = (now_ms() / 1000) as i64;
    let grace = settings.grace_minutes as i64 * 60;
    for row in rows {
        let Some(until) = row.until else { continue };
        if now < until {
            continue;
        }
        if row.online && st.overstay_warned.lock().unwrap().insert(row.username.clone()) {
            st.log(
                app,
                "warn",
                format!("{} is still connected after the booked time ({} min ago)", row.username, (now - until) / 60),
            );
        }
        if settings.auto_cleanup && now >= until + grace {
            match router.clear(&row).await {
                Ok(()) => {
                    st.overstay_warned.lock().unwrap().remove(&row.username);
                    st.log(app, "info", format!("Removed expired login {}", row.username));
                }
                Err(e) => st.log(app, "error", format!("Could not remove {}: {e}", row.username)),
            }
        }
    }
}

pub async fn run(app: AppHandle, st: Arc<AppState>) {
    let mut last_sweep: Option<std::time::Instant> = None;
    loop {
        tick(&app, &st).await;
        if last_sweep.is_none_or(|t| t.elapsed() >= Duration::from_secs(60)) {
            sweep(&app, &st).await;
            last_sweep = Some(std::time::Instant::now());
        }
        // Wake at least every minute so the sweep keeps its pace.
        let wait = Duration::from_secs(st.settings().poll_seconds.min(60));
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = st.wake.notified() => {}
        }
    }
}
