import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "School Asset Intelligence",
  description: "Local-first school device inventory and audit workspace.",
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
