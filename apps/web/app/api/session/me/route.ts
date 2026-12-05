import { NextResponse } from "next/server";
import { backendFetch } from "../../_lib/backend";

export async function GET() {
  try {
    const upstream = await backendFetch("/api/v1/auth/me");
    if (!upstream.ok) {
      return NextResponse.json({ error: "Not signed in." }, { status: 401 });
    }
    return NextResponse.json(await upstream.json(), {
      headers: { "Cache-Control": "no-store" },
    });
  } catch {
    return NextResponse.json({ error: "The inventory server is unavailable." }, { status: 503 });
  }
}
