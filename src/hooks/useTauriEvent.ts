import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

/** Listens for an event from Rust for as long as the component is mounted. */
export function useTauriEvent<T>(name: string, handler: (payload: T) => void) {
  const latest = useRef(handler);
  latest.current = handler;

  useEffect(() => {
    const unlisten = listen<T>(name, (event) => latest.current(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, [name]);
}
