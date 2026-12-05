import { forwardBackend } from "../../../../_lib/proxy";

type Context = { params: Promise<{ staffId: string }> };

export async function POST(request: Request, context: Context) {
  const { staffId } = await context.params;
  return forwardBackend(request, "/api/v1/staff/" + encodeURIComponent(staffId) + "/deactivate");
}
