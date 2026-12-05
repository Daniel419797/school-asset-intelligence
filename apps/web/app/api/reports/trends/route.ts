import { forwardBackend } from "../../_lib/proxy";

export async function GET(request: Request) {
  return forwardBackend(request, "/api/v1/reports/trends");
}
