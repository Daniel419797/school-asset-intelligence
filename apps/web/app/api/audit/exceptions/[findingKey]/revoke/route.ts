import { forwardBackend } from "../../../../../_lib/proxy";

type Context = { params: Promise<{ findingKey: string }> };

export async function POST(request: Request, context: Context) {
  const { findingKey } = await context.params;
  return forwardBackend(request, `/api/v1/audit/exceptions/${encodeURIComponent(findingKey)}/revoke`);
}
