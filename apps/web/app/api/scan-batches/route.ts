import { forwardBackend } from "../_lib/proxy";

export async function GET(request: Request) {
  return forwardBackend(request, "/api/v1/scan-batches");
}

export async function POST(request: Request) {
  return forwardBackend(request, "/api/v1/scan-batches");
}
