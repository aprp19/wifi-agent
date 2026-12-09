import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { api, type Health, type LogLine } from "../api";
import { toast } from "../lib";
import { useTauriEvent } from "./useTauriEvent";

/** Health and log of the worker in Rust, kept current by its events. Toasts what happens while hidden. */
export function useAgent(onProblem: () => void) {
  const [health, setHealth] = useState<Health | null>(null);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const problem = useRef(onProblem);
  problem.current = onProblem;

  useEffect(() => {
    api.getHealth().then(setHealth, console.error);
    api.getLogs().then(setLogs, console.error);
  }, []);

  useTauriEvent<Health>("agent-health", setHealth);
  useTauriEvent<LogLine>("agent-log", (line) => {
    setLogs((all) => [...all.slice(-299), line]);
    if (line.level === "error" || line.level === "warn") problem.current();
    if (line.level === "warn") toast("Wi-Fi guest over time", line.text).catch(console.error);
    if (line.level === "ok") toast("Wi-Fi login made", line.text).catch(console.error);
    else if (line.level === "error" && line.text.startsWith("Could not make")) {
      toast("Wi-Fi login failed", line.text).catch(console.error);
    }
  });

  return { health, logs };
}

/** The day's paid orders. Asks again when the search or the date changes. */
export function useOrders(date: string, q: string, enabled: boolean) {
  return useQuery({
    queryKey: ["orders", date, q],
    queryFn: () => api.findOrders(date, q),
    enabled,
    // Typing in the search box keeps the list on screen until the new one arrives, so rows
    // slide into place instead of vanishing and re-entering on every keystroke.
    placeholderData: keepPreviousData,
    refetchInterval: 30_000,
  });
}
