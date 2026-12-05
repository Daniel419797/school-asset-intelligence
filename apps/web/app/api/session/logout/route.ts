import { NextResponse } from "next/server";
import { backendFetch, sessionCookieName } from "../../_lib/backend";

export async function POST() {
  try {
    await backendFetch("/api/v1/auth/logout", { method: "POST" });
  } catch {
    // Clear the browser session even if the API is offline; the server token expires.
  }
  const response = NextResponse.json({ ok: true });
  response.cookies.set(sessionCookieName, "", {
    httpOnly: true,
    secure: process.env.NODE_ENV === "production",
    sameSite: "strict",
    path: "/",
    maxAge: 0,
  });
  return response;
}
