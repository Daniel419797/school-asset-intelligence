import { forwardBackend } from "../../_lib/proxy";

export async function GET(request: Request) {
  const url = new URL(request.url);
  const query = url.searchParams.toString();
  return forwardBackend(request, `/api/v1/inventory/assets${query ? `?${query}` : ""}`);
}

export async function POST(request: Request) {
  return forwardBackend(request, "/api/v1/inventory/assets");
}
