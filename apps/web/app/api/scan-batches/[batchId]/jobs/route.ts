import { forwardBackend } from "../../../_lib/proxy";

export async function GET(request: Request, context: { params: Promise<{ batchId: string }> }) {
  const { batchId } = await context.params;
  return forwardBackend(request, "/api/v1/scan-batches/" + encodeURIComponent(batchId) + "/jobs");
}
