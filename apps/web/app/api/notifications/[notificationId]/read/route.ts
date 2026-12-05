import { forwardBackend } from "../../../../_lib/proxy";

export async function POST(request: Request, context: { params: Promise<{ notificationId: string }> }) {
  const { notificationId } = await context.params;
  return forwardBackend(request, `/api/v1/notifications/${encodeURIComponent(notificationId)}/read`);
}
