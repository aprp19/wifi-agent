import { useQueryClient } from "@tanstack/react-query";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Radio, ScrollText, Settings as SettingsIcon, X } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import logo from "./assets/logo.svg";
import { api } from "./api";
import { Home } from "./components/Home";
import type { Prefs } from "./components/SettingsPanel";
import { useAgent, useOrders } from "./hooks/useAgent";
import { useTauriEvent } from "./hooks/useTauriEvent";
import { useUpdater } from "./hooks/useUpdater";
import { readJson, writeJson } from "./lib";
import { spring, windowVariants } from "./motion";

// Secondary screens load the first time they are opened.
const ActivityPanel = lazy(() => import("./components/ActivityPanel"));
const LivePanel = lazy(() => import("./components/LivePanel"));
const SettingsPanel = lazy(() => import("./components/SettingsPanel"));

const win = getCurrentWindow();

type Panel = "activity" | "live" | "settings" | null;

const today = () => {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
};

export default function App() {
  const queryClient = useQueryClient();
  const [panel, setPanel] = useState<Panel>(null);
  const [unread, setUnread] = useState(false);
  const [visible, setVisible] = useState(false);
  const [error, setError] = useState("");
  const [configured, setConfigured] = useState(true);
  const [query, setQuery] = useState("");
  const [date, setDate] = useState(today);
  const [prefs, setPrefs] = useState<Prefs>(() => ({
    alwaysOnTop: true,
    autoHide: false,
    ...readJson<Partial<Prefs>>("prefs", {}),
  }));
  const searchRef = useRef<HTMLInputElement>(null);
  const hideTimer = useRef<number>(undefined);
  const updater = useUpdater();
  const { health, logs } = useAgent(() => setUnread(true));
  const orders = useOrders(date, query.trim(), configured);

  const showError = (cause: unknown) => {
    console.error(cause);
    setError(cause instanceof Error ? cause.message : String(cause));
  };

  function hide() {
    window.clearTimeout(hideTimer.current);
    setVisible(false);
    setError("");
    // Give the closing animation time to finish.
    hideTimer.current = window.setTimeout(() => win.hide().catch(showError), 170);
  }

  function shown() {
    window.clearTimeout(hideTimer.current);
    setVisible(true);
    setDate(today());
    searchRef.current?.focus();
    queryClient.invalidateQueries();
  }

  const checkConfigured = () =>
    api.isConfigured().then((ok) => {
      setConfigured(ok);
      // First run: nothing to connect to yet.
      if (!ok) setPanel("settings");
    }, showError);

  useTauriEvent("launcher-shown", shown);
  useTauriEvent("launcher-hide", hide);
  useTauriEvent("tray-settings", () => setPanel("settings"));

  useEffect(() => {
    // Fetch the panels' code now so the first open slides in at once instead of waiting.
    void import("./components/SettingsPanel");
    void import("./components/ActivityPanel");
    void import("./components/LivePanel");
    void checkConfigured();
    // The window may already be visible, for example after a reload in development.
    win.isVisible().then((isVisible) => isVisible && shown(), showError);
  }, []);

  useEffect(() => {
    writeJson("prefs", prefs);
    win.setAlwaysOnTop(prefs.alwaysOnTop).catch(showError);
  }, [prefs]);

  useEffect(() => {
    const unlisten = win.onFocusChanged(({ payload: focused }) => {
      if (focused || !prefs.autoHide) return;
      // Dragging the window can drop focus for a moment, so check again.
      window.setTimeout(async () => {
        if (!(await win.isFocused())) hide();
      }, 150);
    });
    return () => void unlisten.then((stop) => stop());
  }, [prefs.autoHide]);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.ctrlKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setPanel(null);
        // Wait for the panel to close so the search box can take focus.
        window.setTimeout(() => searchRef.current?.select());
      } else if (event.key === "Escape") {
        event.preventDefault();
        if (panel) setPanel(null);
        else hide();
      }
    }
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [panel]);

  const message =
    error ||
    (!configured ? "Set up the backend and the router in Settings to start." : "") ||
    (health?.backend === "error" ? `Backend: ${health.backend_message}` : "") ||
    (health?.router === "error" ? `Router: ${health.router_message}` : "");

  return (
    <m.div
      id="shell"
      className={panel ? "panel-open" : undefined}
      variants={windowVariants}
      initial="closed"
      animate={visible ? "open" : "closed"}
    >
      <header data-tauri-drag-region>
        <span className="logo" data-tauri-drag-region>
          <img src={logo} alt="" draggable={false} data-tauri-drag-region />
        </span>
        <span className="title" data-tauri-drag-region>Pelita WiFi Agent</span>
        <button className="ghost" title="Who is connected" aria-label="Live" onClick={() => setPanel("live")}>
          <Radio />
        </button>
        <button
          className="ghost"
          title="Activity"
          aria-label="Activity"
          onClick={() => {
            setPanel("activity");
            setUnread(false);
          }}
        >
          <ScrollText />
          {unread && panel !== "activity" && (
            <m.i id="badge" initial={{ scale: 0 }} animate={{ scale: 1 }} transition={spring} />
          )}
        </button>
        <button className="ghost" title="Settings" aria-label="Settings" onClick={() => setPanel("settings")}>
          <SettingsIcon />
        </button>
        <button className="ghost" title="Minimize" aria-label="Minimize" onClick={() => win.minimize().catch(showError)}>
          <Minus />
        </button>
        <button className="ghost close" title="Hide to tray" aria-label="Hide to tray" onClick={hide}>
          <X />
        </button>
      </header>

      <AnimatePresence initial={false}>
        {message && (
          <m.div
            key="error"
            className="error-wrap"
            initial={{ height: 0, opacity: 0 }}
            animate={{ height: "auto", opacity: 1, transition: spring }}
            exit={{ height: 0, opacity: 0, transition: { duration: 0.15, ease: "easeIn" } }}
          >
            <p id="error" role="alert">{message}</p>
          </m.div>
        )}
      </AnimatePresence>

      <div className="stage">
      <div className="screen">
        <Home
          orders={orders}
          health={health}
          query={query}
          date={date}
          searchRef={searchRef}
          onQuery={setQuery}
          onDate={setDate}
          onError={setError}
        />
      </div>

      <AnimatePresence>
        {panel && (
          <m.div
            key={panel}
            className="panel-layer"
            initial={{ opacity: 0, x: 40 }}
            animate={{ opacity: 1, x: 0, transition: spring }}
            exit={{ opacity: 0, x: 40, transition: { duration: 0.12, ease: "easeIn" } }}
          >
            <Suspense>
              {panel === "activity" ? (
                <ActivityPanel logs={logs} onClose={() => setPanel(null)} />
              ) : panel === "live" ? (
                <LivePanel orders={orders.data ?? []} onClose={() => setPanel(null)} />
              ) : (
                <SettingsPanel
                  prefs={prefs}
                  updater={updater}
                  onPrefs={setPrefs}
                  onError={showError}
                  onSaved={() => void checkConfigured().then(() => api.pollNow())}
                  onClose={() => setPanel(null)}
                />
              )}
            </Suspense>
          </m.div>
        )}
      </AnimatePresence>
      </div>
    </m.div>
  );
}
