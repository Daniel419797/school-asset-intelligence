export type OfflineMutationKind = "condition" | "lifecycle" | "location";
export type OfflineMutationStatus = "pending" | "conflict";

export type OfflineMutation = {
  id: string;
  asset_id: string;
  kind: OfflineMutationKind;
  value: string;
  reason: string;
  expected_updated_at: string;
  created_at: string;
  status: OfflineMutationStatus;
  last_error?: string;
};

const DATABASE_NAME = "school-asset-intelligence";
const STORE_NAME = "asset-mutations";
const DATABASE_VERSION = 1;

function openDatabase(): Promise<IDBDatabase> {
  if (typeof indexedDB === "undefined") {
    return Promise.reject(new Error("This browser does not support local offline storage."));
  }
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE_NAME, DATABASE_VERSION);
    request.onupgradeneeded = () => {
      const database = request.result;
      if (!database.objectStoreNames.contains(STORE_NAME)) {
        const store = database.createObjectStore(STORE_NAME, { keyPath: "id" });
        store.createIndex("created_at", "created_at", { unique: false });
        store.createIndex("status", "status", { unique: false });
      }
    };
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error ?? new Error("Unable to open offline storage."));
  });
}

function notifyQueueChanged() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new Event("sai:offline-queue-changed"));
  }
}

export async function enqueueOfflineMutation(
  input: Omit<OfflineMutation, "id" | "created_at" | "status"> & { id?: string },
): Promise<OfflineMutation> {
  const entry: OfflineMutation = {
    ...input,
    id: input.id ?? crypto.randomUUID(),
    created_at: new Date().toISOString(),
    status: "pending",
  };
  const database = await openDatabase();
  await new Promise<void>((resolve, reject) => {
    const transaction = database.transaction(STORE_NAME, "readwrite");
    transaction.objectStore(STORE_NAME).add(entry);
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error("Unable to save offline change."));
    transaction.onabort = () => reject(transaction.error ?? new Error("Offline change was not saved."));
  });
  database.close();
  notifyQueueChanged();
  return entry;
}

export async function getOfflineMutations(): Promise<OfflineMutation[]> {
  const database = await openDatabase();
  const entries = await new Promise<OfflineMutation[]>((resolve, reject) => {
    const request = database.transaction(STORE_NAME, "readonly").objectStore(STORE_NAME).getAll();
    request.onsuccess = () => resolve(request.result as OfflineMutation[]);
    request.onerror = () => reject(request.error ?? new Error("Unable to read offline changes."));
  });
  database.close();
  return entries.sort((left, right) => left.created_at.localeCompare(right.created_at));
}

async function updateOfflineMutation(entry: OfflineMutation): Promise<void> {
  const database = await openDatabase();
  await new Promise<void>((resolve, reject) => {
    const transaction = database.transaction(STORE_NAME, "readwrite");
    transaction.objectStore(STORE_NAME).put(entry);
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error("Unable to update offline change."));
  });
  database.close();
}

export async function removeOfflineMutation(id: string): Promise<void> {
  const database = await openDatabase();
  await new Promise<void>((resolve, reject) => {
    const transaction = database.transaction(STORE_NAME, "readwrite");
    transaction.objectStore(STORE_NAME).delete(id);
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error ?? new Error("Unable to remove offline change."));
  });
  database.close();
  notifyQueueChanged();
}

async function rebaseNextMutation(
  completed: OfflineMutation,
  nextUpdatedAt: string,
): Promise<void> {
  const entries = await getOfflineMutations();
  const next = entries.find((entry) =>
    entry.asset_id === completed.asset_id &&
    entry.status === "pending" &&
    entry.created_at >= completed.created_at &&
    entry.expected_updated_at === completed.expected_updated_at
  );
  if (!next) return;

  // Preserve the order of local edits while advancing only the next edit.
  // Each successful server response will advance the following edit in turn.
  await updateOfflineMutation({ ...next, expected_updated_at: nextUpdatedAt });
}

export async function flushOfflineMutations(): Promise<{ synced: number; conflicts: number }> {
  if (typeof navigator !== "undefined" && !navigator.onLine) {
    return { synced: 0, conflicts: 0 };
  }

  let synced = 0;
  let conflicts = 0;

  // Read the queue again after each mutation. A successful edit may rebase
  // the next edit for the same asset onto the server's new version.
  while (true) {
    const entry = (await getOfflineMutations()).find((item) => item.status === "pending");
    if (!entry) break;

    try {
      const response = await fetch(
        "/api/inventory/assets/" + encodeURIComponent(entry.asset_id) + "/" + entry.kind,
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          credentials: "same-origin",
          body: JSON.stringify({
            mutation_id: entry.id,
            [entry.kind]: entry.value,
            reason: entry.reason,
            expected_updated_at: entry.expected_updated_at,
          }),
        },
      );

      if (response.ok) {
        // The API returns the canonical asset with its new updated_at value.
        // Rebase only the next queued edit for this asset, preserving ordered
        // local changes without weakening concurrency checks against other staff.
        const updatedAsset = await response.json().catch(() => null) as { updated_at?: string } | null;
        await removeOfflineMutation(entry.id);
        if (updatedAsset?.updated_at) {
          await rebaseNextMutation(entry, updatedAsset.updated_at);
        }
        synced += 1;
        continue;
      }

      const result = await response.json().catch(() => ({}));
      if (response.status === 409 || (response.status >= 400 && response.status < 500 && response.status !== 401 && response.status !== 403)) {
        await updateOfflineMutation({
          ...entry,
          status: "conflict",
          last_error: result.error ?? "The asset changed or the update is no longer valid. Review the latest asset before retrying.",
        });
        conflicts += 1;
        notifyQueueChanged();
        continue;
      }

      // Authentication and server failures pause the queue; do not discard work.
      break;
    } catch {
      // A network failure leaves the current and remaining items pending.
      break;
    }
  }

  if (synced > 0) {
    window.dispatchEvent(new Event("sai:offline-sync-complete"));
  }
  notifyQueueChanged();
  return { synced, conflicts };
}
