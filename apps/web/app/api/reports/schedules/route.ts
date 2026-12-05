import { forwardBackend } from "../../_lib/proxy";

export async function GET(request: Request) {
  const query = new URL(request.url).searchParams.toString();
  return forwardBackend(request, `/api/v1/reports/schedules${query ? `?${query}` : ""}`);
}

export async function POST(request: Request) {
  return forwardBackend(request, "/api/v1/reports/schedules");
}
