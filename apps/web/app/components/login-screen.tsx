"use client";

import { FormEvent, useState } from "react";

type Props = { onSignedIn: (staff: { id: string; email: string; display_name: string; role: string }) => void };

export function LoginScreen({ onSignedIn }: Props) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setBusy(true);
    setError("");
    try {
      const response = await fetch("/api/session/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email, password }),
      });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? "Sign-in failed.");
      onSignedIn(result.staff);
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to sign in.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="login-shell">
      <section className="login-panel">
        <div className="brand-mark">SAI<span> / </span>01</div>
        <p className="eyebrow">SCHOOL ASSET INTELLIGENCE</p>
        <h1>Know what the school owns.</h1>
        <p className="login-copy">A shared, evidence-led workspace for device inventory, inspections and asset history.</p>
        <form onSubmit={submit} className="login-form">
          <label>
            Staff email
            <input type="email" autoComplete="username" value={email} onChange={(event) => setEmail(event.target.value)} required />
          </label>
          <label>
            Password
            <input type="password" autoComplete="current-password" value={password} onChange={(event) => setPassword(event.target.value)} required />
          </label>
          {error && <p className="form-error" role="alert">{error}</p>}
          <button className="primary-button" type="submit" disabled={busy}>
            {busy ? "Signing in…" : "Sign in"}
          </button>
        </form>
        <p className="login-footnote">Access is restricted to authorized school staff.</p>
      </section>
    </main>
  );
}
