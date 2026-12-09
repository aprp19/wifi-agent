import { useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { Check, Copy, RefreshCw, Search, UserPlus, Wifi, X } from "lucide-react";
import { AnimatePresence } from "motion/react";
import * as m from "motion/react-m";
import { useState, type Ref } from "react";
import { api, duration, reason, type Health, type MadeLogin, type OrderLine } from "../api";
import { rise, spring, stagger } from "../motion";

interface Props {
  orders: UseQueryResult<OrderLine[]>;
  health: Health | null;
  query: string;
  date: string;
  searchRef: Ref<HTMLInputElement>;
  onQuery: (q: string) => void;
  onDate: (d: string) => void;
  onError: (message: string) => void;
}

const hm = (iso: string) =>
  new Date(iso).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
const DURATIONS = [60, 120, 180, 240, 480, 720, 1440];

function CopyButton({ text, label }: { text: string; label: string }) {
  const [done, setDone] = useState(false);
  return (
    <button
      className="ghost"
      title={`Copy ${label}`}
      aria-label={`Copy ${label}`}
      onClick={() => {
        void navigator.clipboard.writeText(text);
        setDone(true);
        window.setTimeout(() => setDone(false), 1200);
      }}
    >
      {done ? <Check /> : <Copy />}
    </button>
  );
}

function Result({ made, who, onClose }: { made: MadeLogin; who: string; onClose: () => void }) {
  return (
    <m.div
      className="result-wrap"
      initial={{ height: 0, opacity: 0 }}
      animate={{ height: "auto", opacity: 1, transition: spring }}
      exit={{ height: 0, opacity: 0, transition: { duration: 0.15, ease: "easeIn" } }}
    >
    <div className="result">
      <div className="result-head">
        <strong>Login for {who}</strong>
        <button className="ghost" aria-label="Close" onClick={onClose}>
          <X />
        </button>
      </div>
      {[
        ["Username", made.username],
        ["Password", made.password],
      ].map(([label, value]) => (
        <div className="cred" key={label}>
          <span className="muted">{label}</span>
          <code>{value}</code>
          <CopyButton text={value} label={label.toLowerCase()} />
        </div>
      ))}
      <small className="muted">Usable for up to {duration(made.limit_uptime_seconds)}.</small>
      {!made.on_router && (
        <small className="bad">Not on the router yet: {made.error}. The agent keeps trying.</small>
      )}
    </div>
    </m.div>
  );
}

export function Home({ orders, health, query, date, searchRef, onQuery, onDate, onError }: Props) {
  const queryClient = useQueryClient();
  const [made, setMade] = useState<{ login: MadeLogin; who: string } | null>(null);
  const [busy, setBusy] = useState("");
  const [name, setName] = useState("");
  const [minutes, setMinutes] = useState(120);

  async function make(code: string, who: string) {
    setBusy(code || "free");
    try {
      const login = await api.makeLogin(code, who, minutes);
      setMade({ login, who: who || code || "guest" });
      onError("");
      void queryClient.invalidateQueries({ queryKey: ["orders"] });
    } catch (e) {
      onError(reason(e));
    } finally {
      setBusy("");
    }
  }

  const list = orders.data ?? [];
  const dot = (s?: string) => (s === "ok" ? "online" : s === "error" ? "offline" : "maintenance");

  return (
    <m.main variants={stagger(0.05, 0.03)}>
      <m.div variants={rise}>
        <h1>Wi-Fi logins</h1>
        <p className="muted">Paid bookings are automatic. Walk-ins: make one here.</p>
      </m.div>

      <m.div className="find" variants={rise}>
        <label className="search">
          <Search />
          <input
            ref={searchRef}
            type="search"
            placeholder="Search guests"
            autoComplete="off"
            value={query}
            onChange={(event) => onQuery(event.target.value)}
          />
          <kbd>Ctrl K</kbd>
        </label>
        <input className="date" type="date" value={date} onChange={(event) => onDate(event.target.value)} aria-label="Day" />
      </m.div>

      <m.div className="scroll" variants={rise}>
        <AnimatePresence>
          {made && <Result made={made.login} who={made.who} onClose={() => setMade(null)} />}
        </AnimatePresence>

        <h2>Guests</h2>
        <m.div id="orders" variants={stagger(0.035)}>
          <AnimatePresence mode="popLayout">
            {list.map((o) => (
              <m.div
                className="order"
                key={o.code}
                layout="position"
                variants={rise}
                exit={{ opacity: 0, scale: 0.9, transition: { duration: 0.14 } }}
                transition={spring}
              >
                <span className="tile">
                  <Wifi />
                </span>
                <div className="who">
                  <strong>{o.customer || "Guest"}</strong>
                  <small className="muted">
                    {o.service} · {o.sessions.map((s) => `${hm(s.start_at)}-${hm(s.end_at)}`).join(", ")}
                  </small>
                  {o.vouchers.map((v) => (
                    <small key={v.uid} className="voucher">
                      <i className={`dot ${v.status === "provisioned" ? "online" : v.status === "failed" ? "offline" : "maintenance"}`} />
                      <code>{v.username}</code><span className="muted">·</span><code>{v.password}</code>
                      <CopyButton text={`${v.username} ${v.password}`} label="login" />
                    </small>
                  ))}
                </div>
                <m.button
                  whileTap={{ scale: 0.95, transition: spring }}
                  disabled={busy === o.code}
                  onClick={() => void make(o.code, o.customer)}
                >
                  {o.vouchers.length ? "Another" : "Make"}
                </m.button>
              </m.div>
            ))}
          </AnimatePresence>
        </m.div>
        {orders.isSuccess && list.length === 0 && <p className="muted">No paid bookings found for this day.</p>}
        {orders.isError && <p className="muted">Could not load bookings.</p>}

        <h2>Without a booking</h2>
        <div className="group">
          <label className="option field">
            <span>Name</span>
            <input className="plain" placeholder="Optional" value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="option field">
            <span>Usable for</span>
            <select value={minutes} onChange={(e) => setMinutes(Number(e.target.value))}>
              {DURATIONS.map((d) => (
                <option key={d} value={d}>{duration(d * 60)}</option>
              ))}
            </select>
          </label>
          <div className="option">
            <span className="muted">Not tied to a payment</span>
            <button disabled={busy === "free"} onClick={() => void make("", name)}>
              <UserPlus /> Make login
            </button>
          </div>
        </div>
      </m.div>

      <m.div className="status" variants={rise}>
        <span><i className={`dot ${dot(health?.backend)}`} />Backend</span>
        <span><i className={`dot ${dot(health?.router)}`} />Router</span>
        {health?.last_poll_ms ? (
          <span>Checked {new Date(health.last_poll_ms).toLocaleTimeString([], { timeStyle: "short" })}</span>
        ) : null}
      </m.div>

      <m.footer variants={rise}>
        <span id="avatar"><Wifi /></span>
        <div>
          <strong>{health?.made ?? 0} made</strong>
          <small className="muted">{health?.failed ?? 0} failed this session</small>
        </div>
        <button className="ghost" title="Check for new logins now" aria-label="Check now" onClick={() => void api.pollNow()}>
          <RefreshCw />
        </button>
      </m.footer>
    </m.main>
  );
}
