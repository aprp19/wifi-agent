import { invoke } from "@tauri-apps/api/core";
import type { Update } from "@tauri-apps/plugin-updater";
import { useEffect, useRef, useState } from "react";
import { toast } from "../lib";

const CHECK_MS = 6 * 60 * 60 * 1000;

export function useUpdater() {
  const [configured, setConfigured] = useState(false);
  const [update, setUpdate] = useState<Update | null>(null);
  const [message, setMessage] = useState("Automatic updates are not set up yet.");
  const [busy, setBusy] = useState(false);
  const announced = useRef("");

  async function check() {
    // Loaded only when needed.
    const { check } = await import("@tauri-apps/plugin-updater");
    const found = await check();
    setUpdate(found);
    setMessage(found ? `Version ${found.version} is available.` : "You are up to date.");
    if (found && announced.current !== found.version) {
      announced.current = found.version;
      await toast("Update available", `Open Settings to install ${found.version}.`);
    }
  }

  async function run() {
    setBusy(true);
    try {
      if (update) {
        setMessage("Downloading the update...");
        await update.downloadAndInstall(); // Windows closes the app to install
      } else {
        await check();
      }
    } catch (error) {
      setMessage(`Update failed: ${error}`);
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => {
    invoke<boolean>("updates_configured").then((on) => {
      setConfigured(on);
      if (on) setMessage("");
    }, console.error);
  }, []);

  useEffect(() => {
    if (!configured) return;
    // Background checks fail quietly, for example when offline.
    const quietly = () => void check().catch(console.error);
    quietly();
    const timer = window.setInterval(quietly, CHECK_MS);
    return () => window.clearInterval(timer);
  }, [configured]);

  return { configured, update, message, busy, run };
}

export type Updater = ReturnType<typeof useUpdater>;
