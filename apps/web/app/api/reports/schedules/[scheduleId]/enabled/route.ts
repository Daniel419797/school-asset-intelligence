import { forwardBackend } from "../../../../_lib/proxy";

export async function PATCH(request: Request, context: { params: Promise<{ scheduleId: string }> }) {
  const { scheduleId } = await context.params;
  return forwardBackend(request, `/api/v1/reports/schedules/${encodeURIComponent(scheduleId)}/enabled`);
}
