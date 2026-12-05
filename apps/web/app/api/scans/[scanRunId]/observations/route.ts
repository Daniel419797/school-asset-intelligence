import { forwardBackend } from "../../../../_lib/proxy";

type Context = { params: Promise<{ scanRunId: string }> };

export async function GET(request: Request, context: Context) {
  const { scanRunId } = await context.params;
  return forwardBackend(request, `/api/v1/scans/${encodeURIComponent(scanRunId)}/observations`);
}
