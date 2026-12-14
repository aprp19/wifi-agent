import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";
import { api, duration, type LoginRow, type OrderLine } from "../api";

const LIVE_MS = 10_000;

const hm = (unix: number) =>
  new Date(unix * 1000).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
const mb = (bytes: number) => `${(bytes / 1_048_576).toFixed(bytes > 104_857_600 ? 0 : 1)} MB`;

interface Props {
  /** Today's orders, to put a guest's name next to their login. */
  orders: OrderLine[];
  onClose: () => void;
}

function Row({ row, who, now }: { row: LoginRow; who: string; now: number }) {
  const over = row.online && row.until !== null && now >= row.until;
  const ended = row.until !== null && now >= row.until;
  const pct = row.limit_seconds ? Math.min(100, Math.round((row.used_seconds / row.limit_seconds) * 100)) : 0;
  return (
    <li className={over ? "over" : undefined}>
      <div className="live-head">
        <strong>{who || row.username}</strong>
        <span className="muted">
          <i className={`dot ${over ? "maintenance" : row.online ? "online" : "idle"}`} />
          {over ? "over time" : row.online ? "online" : ended ? "ended" : "not connected"}
        </span>
      </div>
      <small className="muted">
        {who && <code>{row.username}</code>}
        {[row.online ? row.address : "", row.until !== null ? `until ${hm(row.until)}` : ""].filter(Boolean).map((t, i) => (
          <span key={t}>{(who || i > 0) && " · "}{t}</span>
        ))}
      </small>
      <div className="meter" aria-label="Time used">
        <i style={{ width: `${pct}%` }} />
      </div>
      <small className="muted">
        {duration(row.used_seconds)} of {duration(row.limit_seconds)} used · {mb(row.bytes_in + row.bytes_out)}
      </small>
    </li>
  );
}

/** Who is on the Wi-Fi now, read from the router while this panel is open. */
export default function LivePanel({ orders, onClose }: Props) {
  const live = useQuery({ queryKey: ["live"], queryFn: api.getLive, refetchInterval: LIVE_MS, retry: 0 });
  const names = new Map(orders.flatMap((o) => o.vouchers.map((v) => [v.username, o.customer] as const)));
  const now = Math.floor(Date.now() / 1000);
  // Online first, then the ones whose booking ends soonest.
  const rows = [...(live.data ?? [])].sort(
    (a, b) => Number(b.online) - Number(a.online) || (a.until ?? Infinity) - (b.until ?? Infinity),
  );
  const online = rows.filter((r) => r.online).length;

  return (
    <aside>
      <div className="panel-head">
        <h2>Connected</h2>
        <button className="ghost" aria-label="Close" onClick={onClose}>
          <X />
        </button>
      </div>
      {live.isError && <p className="bad">{String(live.error)}</p>}
      {live.isSuccess && (
        <p className="muted">
          {online} online · {rows.length} login{rows.length === 1 ? "" : "s"} on the router
        </p>
      )}
      {live.isSuccess && rows.length === 0 && <p className="muted">No logins made by the agent are on the router.</p>}
      <ul>
        {rows.map((r) => (
          <Row key={r.id} row={r} who={names.get(r.username) ?? r.label} now={now} />
        ))}
      </ul>
    </aside>
  );
}
