"use client";

import { FormEvent, useEffect, useState } from "react";
import type { Staff, StaffAdminEvent, StaffRole, StaffUser } from "@/lib/types";

const roles: StaffRole[] = ["administrator", "inventory_manager", "technician", "viewer"];

export default function StaffPage() {
  const [current, setCurrent] = useState<Staff | null>(null);
  const [authLoading, setAuthLoading] = useState(true);
  const [users, setUsers] = useState<StaffUser[]>([]);
  const [events, setEvents] = useState<Record<string, StaffAdminEvent[]>>({});
  const [reasons, setReasons] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

  async function loadStaff() {
    setLoading(true);
    setError("");
    try {
      const response = await fetch("/api/staff", { cache: "no-store" });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to load staff accounts.");
      setUsers(result as StaffUser[]);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to load staff accounts.");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    fetch("/api/session/me", { cache: "no-store" })
      .then(async (response) => response.ok ? (await response.json()) as Staff : null)
      .then((staff) => setCurrent(staff))
      .catch(() => setCurrent(null))
      .finally(() => setAuthLoading(false));
  }, []);

  useEffect(() => {
    if (current?.role === "administrator") void loadStaff();
    else if (current) setLoading(false);
  }, [current]);

  async function createStaff(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    setNotice("");
    const formElement = event.currentTarget;
    const form = new FormData(formElement);
    const payload = {
      email: String(form.get("email") ?? ""),
      display_name: String(form.get("display_name") ?? ""),
      password: String(form.get("password") ?? ""),
      role: String(form.get("role") ?? "viewer"),
      reason: String(form.get("reason") ?? ""),
    };
    try {
      const response = await fetch("/api/staff", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Unable to create staff account.");
      formElement.reset();
      setNotice("Staff account created and administration event recorded.");
      await loadStaff();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to create staff account.");
    } finally {
      setBusy(false);
    }
  }

  async function changeRole(user: StaffUser) {
    const reason = reasons[user.id]?.trim();
    if (!reason) {
      setError("Enter a reason before changing a staff role.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/staff/" + user.id + "/role", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ role: user.role, reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Role update failed.");
      setNotice("Role updated and administration event recorded.");
      setReasons((previous) => ({ ...previous, [user.id]: "" }));
      await loadStaff();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Role update failed.");
    } finally {
      setBusy(false);
    }
  }

  async function deactivate(user: StaffUser) {
    const reason = reasons[user.id]?.trim();
    if (!reason) {
      setError("Enter a reason before deactivating a staff account.");
      return;
    }
    setBusy(true);
    setError("");
    setNotice("");
    try {
      const response = await fetch("/api/staff/" + user.id + "/deactivate", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ reason }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Account deactivation failed.");
      setNotice("Account deactivated. Existing sessions are now rejected.");
      setReasons((previous) => ({ ...previous, [user.id]: "" }));
      await loadStaff();
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Account deactivation failed.");
    } finally {
      setBusy(false);
    }
  }

  async function toggleHistory(userId: string) {
    if (events[userId]) {
      setEvents((previous) => {
        const next = { ...previous };
        delete next[userId];
        return next;
      });
      return;
    }
    const response = await fetch("/api/staff/" + userId + "/history", { cache: "no-store" });
    const result = await response.json();
    if (!response.ok) {
      setError(result.error ?? "Unable to load staff history.");
      return;
    }
    setEvents((previous) => ({ ...previous, [userId]: result as StaffAdminEvent[] }));
  }

  if (authLoading) {
    return <main className="staff-page"><p>Checking administrator access…</p></main>;
  }
  if (!current) {
    return <main className="staff-page"><a href="/">← Return to sign in</a><p>Sign in with an administrator account to manage staff access.</p></main>;
  }
  if (current.role !== "administrator") {
    return <main className="staff-page"><a href="/">← Back to inventory</a><h1>Access restricted</h1><p>Only administrators can manage staff accounts.</p></main>;
  }

  return (
    <main className="staff-page">
      <header className="staff-page-header">
        <div><a href="/">← Back to inventory</a><p className="eyebrow">ACCESS CONTROL / ADMINISTRATION</p><h1>Staff access</h1><p>Manage staff roles and account status. Every administrative change requires a reason and is retained in the audit history.</p></div>
        <span className="admin-tag">ADMINISTRATOR</span>
      </header>

      {error && <p className="form-error" role="alert">{error}</p>}
      {notice && <p className="form-success" role="status">{notice}</p>}

      <section className="staff-create">
        <div className="section-heading"><div><span className="eyebrow">NEW ACCOUNT</span><h2>Create staff access</h2></div></div>
        <form className="staff-create-form" onSubmit={createStaff}>
          <label>Email<input name="email" type="email" required maxLength={254} /></label>
          <label>Display name<input name="display_name" required maxLength={120} /></label>
          <label>Temporary password<input name="password" type="password" required minLength={12} maxLength={1024} autoComplete="new-password" /></label>
          <label>Role<select name="role" defaultValue="viewer">{roles.map((role) => <option key={role} value={role}>{role.replaceAll("_", " ")}</option>)}</select></label>
          <label className="staff-reason">Reason<textarea name="reason" required maxLength={500} rows={2} placeholder="Why does this person need access?" /></label>
          <button className="primary-button" type="submit" disabled={busy}>{busy ? "Saving…" : "Create account"}</button>
        </form>
      </section>

      <section className="staff-list-section">
        <div className="section-heading"><div><span className="eyebrow">ACCOUNT DIRECTORY</span><h2>Staff accounts</h2></div><span className="count-label">{users.length} accounts</span></div>
        {loading ? <p className="muted-copy">Loading staff accounts…</p> : (
          <div className="staff-list">
            {users.map((user) => (
              <article className="staff-row" key={user.id}>
                <div className="staff-main">
                  <span className="avatar">{user.display_name.slice(0, 1).toUpperCase()}</span>
                  <div><strong>{user.display_name}</strong><small>{user.email}</small></div>
                </div>
                <div className="staff-role-control">
                  <select aria-label={"Role for " + user.display_name} value={user.role} disabled={busy || !user.active} onChange={(event) => setUsers((previous) => previous.map((item) => item.id === user.id ? { ...item, role: event.target.value as StaffRole } : item))}>
                    {roles.map((role) => <option key={role} value={role}>{role.replaceAll("_", " ")}</option>)}
                  </select>
                  <span className={user.active ? "account-state active" : "account-state"}>{user.active ? "Active" : "Deactivated"}</span>
                </div>
                <div className="staff-actions">
                  <input aria-label={"Reason for " + user.display_name} value={reasons[user.id] ?? ""} onChange={(event) => setReasons((previous) => ({ ...previous, [user.id]: event.target.value }))} placeholder="Reason for change" maxLength={500} />
                  <button className="secondary-button" disabled={busy || !user.active} onClick={() => void changeRole(user)}>Save role</button>
                  <button className="secondary-button" disabled={busy || !user.active || user.id === current.id} onClick={() => void deactivate(user)}>Deactivate</button>
                  <button className="text-button" onClick={() => void toggleHistory(user.id)}>History</button>
                </div>
                {events[user.id] && (
                  <ol className="staff-event-list">
                    {events[user.id].map((event) => (
                      <li key={event.id}><strong>{event.action.replaceAll(".", " ")}</strong><span>{event.reason}</span><time>{new Date(event.recorded_at).toLocaleString()}</time></li>
                    ))}
                    {events[user.id].length === 0 && <li>No administration events recorded.</li>}
                  </ol>
                )}
              </article>
            ))}
            {users.length === 0 && <div className="empty-state">No staff accounts found.</div>}
          </div>
        )}
      </section>
    </main>
  );
}
