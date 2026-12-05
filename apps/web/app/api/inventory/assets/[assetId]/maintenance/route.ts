import { forwardBackend } from "../../../../_lib/proxy";

type Context = { params: Promise<{ assetId: string }> };

export async function GET(request: Request, context: Context) {
  const { assetId } = await context.params;
  return forwardBackend(request, "/api/v1/inventory/assets/" + encodeURIComponent(assetId) + "/maintenance");
}

export async function POST(request: Request, context: Context) {
  const { assetId } = await context.params;
  return forwardBackend(request, "/api/v1/inventory/assets/" + encodeURIComponent(assetId) + "/maintenance");
}
