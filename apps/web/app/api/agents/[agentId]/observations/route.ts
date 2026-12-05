import { forwardBackend } from "../../../_lib/proxy";

type Context = { params: Promise<{ agentId: string }> };

export async function GET(request: Request, context: Context) {
  const { agentId } = await context.params;
  return forwardBackend(request, "/api/v1/agents/" + encodeURIComponent(agentId) + "/observations");
}
