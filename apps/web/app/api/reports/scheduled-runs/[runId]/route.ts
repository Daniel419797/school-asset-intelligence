import { forwardBackend } from "../../../_lib/proxy";

export async function GET(request: Request, context: { params: Promise<{ runId: string }> }) {
  const { runId } = await context.params;
  return forwardBackend(request, `/api/v1/reports/scheduled-runs/${encodeURIComponent(runId)}`);
}
