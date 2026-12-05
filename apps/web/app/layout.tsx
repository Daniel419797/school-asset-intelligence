import type { Metadata, Viewport } from "next";
import { ServiceWorkerRegister } from "./components/service-worker-register";
import { OfflineSyncManager } from "./components/offline-sync-manager";
import "./globals.css";

export const metadata: Metadata = {
  title: "School Asset Intelligence",
  description: "Local-first school device inventory and audit workspace.",
  manifest: "/manifest.webmanifest",
};

export const viewport: Viewport = {
  themeColor: "#0b131a",
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body><ServiceWorkerRegister /><OfflineSyncManager />{children}</body>
    </html>
  );
}
