import { NextResponse } from "next/server";
import { apiBaseUrl, sessionCookieName } from "../../_lib/backend";

type LoginResponse = {
  access_token: string;
  expires_at: string;
  staff: {
    id: string;
    email: string;
    display_name: string;
    role: string;
  };
};

export async function POST(request: Request) {
  let body: { email?: string; password?: string };
  try {
    body = await request.json();
  } catch {
    return NextResponse.json({ error: "Invalid request body." }, { status: 400 });
  }

  if (!body.email || !body.password) {
    return NextResponse.json({ error: "Email and password are required." }, { status: 400 });
  }

  let upstream: Response;
  try {
    upstream = await fetch(apiBaseUrl("/api/v1/auth/login"), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ email: body.email, password: body.password }),
      cache: "no-store",
    });
  } catch {
    return NextResponse.json({ error: "The inventory server is unavailable." }, { status: 503 });
  }

  if (!upstream.ok) {
    return NextResponse.json(
      { error: upstream.status === 401 ? "Email or password is incorrect." : "Sign-in failed." },
      { status: upstream.status },
    );
  }

  const session = (await upstream.json()) as LoginResponse;
  const response = NextResponse.json({ staff: session.staff, expires_at: session.expires_at });
  response.cookies.set(sessionCookieName, session.access_token, {
    httpOnly: true,
    secure: process.env.NODE_ENV === "production",
    sameSite: "strict",
    path: "/",
    maxAge: 60 * 60 * 12,
  });
  return response;
}
