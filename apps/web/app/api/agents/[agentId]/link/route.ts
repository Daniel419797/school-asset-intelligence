import { forwardBackend } from "../../../_lib/proxy";

type Context = { params: Promise<{ agentId: string }> };

export async function POST(request: Request, context: Context) {
  const { agentId } = await context.params;
  return forwardBackend(request, "/api/v1/agents/" + encodeURIComponent(agentId) + "/link");
}

export async function DELETE(request: Request, context: Context) {
  const { agentId } = await context.params;
  return forwardBackend(request, "/api/v1/agents/" + encodeURIComponent(agentId) + "/link");
}
