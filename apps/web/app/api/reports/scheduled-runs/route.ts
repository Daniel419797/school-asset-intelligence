import { forwardBackend } from "../../_lib/proxy";

export async function GET(request: Request) {
  const query = new URL(request.url).searchParams.toString();
  return forwardBackend(request, `/api/v1/reports/scheduled-runs${query ? `?${query}` : ""}`);
}
