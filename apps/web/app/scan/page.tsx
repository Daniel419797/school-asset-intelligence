"use client";

import { useEffect, useRef, useState } from "react";

type DetectedCode = { rawValue: string };
type Detector = { detect: (source: HTMLVideoElement) => Promise<DetectedCode[]> };
type DetectorConstructor = new (options?: { formats?: string[] }) => Detector;

function tokenFromValue(value: string): string | null {
  try {
    const parsed = new URL(value);
    const match = parsed.hash.match(/^#qr=([A-Za-z0-9_-]{32,128})$/);
    if (match) return match[1];
  } catch { /* QR payload may be a fragment rather than a complete URL. */ }
  return value.match(/(?:^|#)qr=([A-Za-z0-9_-]{32,128})$/)?.[1] ?? null;
}

export default function ScanPage() {
  const videoRef = useRef<HTMLVideoElement>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const frameRef = useRef<number | null>(null);
  const resolvingRef = useRef(false);
  const [staffReady, setStaffReady] = useState(false);
  const [cameraActive, setCameraActive] = useState(false);
  const [manualToken, setManualToken] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("Scan an asset label to open its record.");

  function stopCamera() {
    if (frameRef.current !== null) cancelAnimationFrame(frameRef.current);
    frameRef.current = null;
    streamRef.current?.getTracks().forEach((track) => track.stop());
    streamRef.current = null;
    setCameraActive(false);
  }

  useEffect(() => {
    let active = true;
    fetch("/api/session/me", { cache: "no-store" })
      .then((response) => {
        if (!response.ok) throw new Error("Sign in before scanning asset labels.");
        if (active) setStaffReady(true);
      })
      .catch((caught) => { if (active) setError(caught instanceof Error ? caught.message : "Authentication required."); });
    return () => { active = false; stopCamera(); };
  }, []);

  async function resolveToken(token: string) {
    if (resolvingRef.current) return;
    resolvingRef.current = true;
    setError("");
    setMessage("Resolving secure asset label…");
    try {
      const response = await fetch("/api/qr/resolve", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ token }),
      });
      const result = await response.json() as { id?: string; error?: string };
      if (!response.ok || !result.id) throw new Error(result.error ?? "This label is invalid or has been revoked.");
      stopCamera();
      window.location.assign("/?assetId=" + encodeURIComponent(result.id));
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "Unable to resolve this label.");
      setMessage("The label could not be resolved. You can scan again.");
      resolvingRef.current = false;
    }
  }

  async function startCamera() {
    setError("");
    if (!navigator.mediaDevices?.getUserMedia) {
      setError("Camera access is unavailable. Use the manual token field below.");
      return;
    }
    const DetectorClass = (window as unknown as { BarcodeDetector?: DetectorConstructor }).BarcodeDetector;
    if (!DetectorClass) {
      setError("This browser does not support built-in QR detection. Use the manual token field below.");
      return;
    }
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: { ideal: "environment" } } });
      streamRef.current = stream;
      const video = videoRef.current;
      if (!video) throw new Error("Camera preview is unavailable.");
      video.srcObject = stream;
      await video.play();
      const detector = new DetectorClass({ formats: ["qr_code"] });
      setCameraActive(true);
      setMessage("Hold the QR label inside the camera frame.");
      const inspect = async () => {
        if (!streamRef.current || resolvingRef.current) return;
        try {
          const codes = await detector.detect(video);
          for (const code of codes) {
            const token = tokenFromValue(code.rawValue);
            if (token) { await resolveToken(token); return; }
          }
        } catch {
          setError("QR detection failed. Adjust the label or enter its token manually.");
        }
        if (streamRef.current) frameRef.current = requestAnimationFrame(() => void inspect());
      };
      frameRef.current = requestAnimationFrame(() => void inspect());
    } catch (caught) {
      stopCamera();
      setError(caught instanceof Error ? caught.message : "Unable to start the camera.");
    }
  }

  if (!staffReady) return <main className="scan-page"><a className="brand-mark" href="/">SAI<span> / </span>01</a><p>{error || "Checking staff session…"}</p><a className="secondary-button" href="/">Return to workspace</a></main>;

  return (
    <main className="scan-page">
      <header className="scan-page-header"><a className="brand-mark" href="/">SAI<span> / </span>01</a><a className="secondary-button" href="/">Back to workspace</a></header>
      <section className="scan-panel">
        <span className="eyebrow">FIELD OPERATIONS <span>/</span> QR SCANNER</span>
        <h1>Identify an asset</h1>
        <p className="page-description">Scan the QR label attached to a laptop. The token is sent in a secure request body, not placed in the page URL.</p>
        <div className="scan-camera-frame">
          <video ref={videoRef} playsInline muted aria-label="QR scanner camera preview" />
          {!cameraActive && <div className="scan-camera-placeholder"><span>▦</span><p>Camera preview will appear here.</p></div>}
        </div>
        <div className="scan-actions">
          {!cameraActive ? <button className="primary-button" onClick={() => void startCamera()}>Start camera scanner</button> : <button className="secondary-button" onClick={stopCamera}>Stop camera</button>}
          <p className="scan-message" aria-live="polite">{message}</p>
        </div>
        {error && <p className="form-error" role="alert">{error}</p>}
        <form className="scan-manual-form" onSubmit={(event) => { event.preventDefault(); void resolveToken(manualToken.trim()); }}>
          <label>Manual token entry<input value={manualToken} onChange={(event) => setManualToken(event.target.value)} placeholder="Paste the QR token" autoComplete="off" /></label>
          <button className="secondary-button" type="submit" disabled={manualToken.trim().length < 32}>Resolve token</button>
        </form>
        <p className="scan-footnote">Camera scanning requires HTTPS or localhost and browser camera permission. Browsers without QR detection can use manual token entry.</p>
      </section>
    </main>
  );
}
