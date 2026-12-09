import { X } from "lucide-react";
import type { LogLine } from "../api";

const time = (ms: number) =>
  new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

interface Props {
  logs: LogLine[];
  onClose: () => void;
}

export default function ActivityPanel({ logs, onClose }: Props) {
  return (
    <aside>
      <div className="panel-head">
        <h2>Activity</h2>
        <button className="ghost" aria-label="Close" onClick={onClose}>
          <X />
        </button>
      </div>
      {logs.length === 0 && <p className="muted">Nothing yet.</p>}
      <ul>
        {[...logs].reverse().map((l, i) => (
          <li key={`${l.ts}-${i}`} className={l.level}>
            <strong>{l.level === "ok" ? "Done" : l.level === "error" ? "Problem" : l.level === "warn" ? "Over time" : "Info"}</strong>
            <span className="muted">{l.text}</span>
            <small className="muted">{time(l.ts)}</small>
          </li>
        ))}
      </ul>
    </aside>
  );
}
