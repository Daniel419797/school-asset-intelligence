import type { Metadata, Viewport } from "next";
import { ServiceWorkerRegister } from "./components/service-worker-register";
import "./globals.css";

export const metadata: Metadata = {
  title: "School Asset Intelligence",
  description: "Local-first school device inventory and audit workspace.",
};

export const viewport: Viewport = {
  themeColor: "#0b131a",
};

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
