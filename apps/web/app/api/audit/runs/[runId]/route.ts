import { forwardBackend } from "../../../_lib/proxy";

type Context = { params: Promise<{ runId: string }> };

export async function GET(request: Request, context: Context) {
  const { runId } = await context.params;
  return forwardBackend(request, `/api/v1/audit/runs/${encodeURIComponent(runId)}`);
}
