import { forwardBackend } from "../../../../../_lib/proxy";

type Context = { params: Promise<{ assetId: string }> };

export async function POST(request: Request, context: Context) {
  const { assetId } = await context.params;
  return forwardBackend(request, "/api/v1/inventory/assets/" + encodeURIComponent(assetId) + "/qr");
}

export async function DELETE(request: Request, context: Context) {
  const { assetId } = await context.params;
  return forwardBackend(request, "/api/v1/inventory/assets/" + encodeURIComponent(assetId) + "/qr");
}
