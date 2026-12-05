"use client";

import { useEffect } from "react";
import { flushOfflineMutations } from "@/lib/offline-mutations";

export function OfflineSyncManager() {
  useEffect(() => {
    let active = true;
    let syncing = false;

    async function sync() {
      if (!active || syncing || !navigator.onLine) return;
      syncing = true;
      try {
        await flushOfflineMutations();
      } catch {
        // Keep queued work intact; the next online or visibility event retries.
      } finally {
        syncing = false;
      }
    }

    function onOnline() {
      void sync();
    }

    function onVisibility() {
      if (document.visibilityState === "visible") void sync();
    }

    function onSynced() {
      window.location.reload();
    }

    window.addEventListener("online", onOnline);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("sai:offline-sync-complete", onSynced);

    return () => {
      active = false;
      window.removeEventListener("online", onOnline);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("sai:offline-sync-complete", onSynced);
    };
  }, []);

  return null;
}
