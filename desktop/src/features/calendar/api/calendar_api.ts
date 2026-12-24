import {
  createCalendarApi,
  type CalendarApi,
  type CalendarAvailabilityResponse,
  type CalendarChangeItemInput,
  type CalendarRangeResponse,
  type CreateCalendarEventInput,
  type UpdateCalendarEventInput,
  type UpdateCalendarSettingsInput,
} from "@misty/work/calendar/calendar_api";
import {
  createPagesApi,
  type AddPageToLibraryResult,
  type CreateOwnerPageInput,
  type ListOwnerPagesParams,
  type PagesApi,
  type UpdateOwnerPageInput,
} from "@misty/work/pages/pages_api";
import { createTasksAPI } from "@misty/work/tasks/tasks_api";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { apiRequest } from "@/api/client/request";

export type {
  AddPageToLibraryResult,
  CalendarApi,
  CalendarAvailabilityResponse,
  CalendarChangeItemInput,
  CalendarRangeResponse,
  CreateCalendarEventInput,
  CreateOwnerPageInput,
  ListOwnerPagesParams,
  PagesApi,
  UpdateCalendarEventInput,
  UpdateCalendarSettingsInput,
  UpdateOwnerPageInput,
};

export interface AssignedSpaceTaskItem {
  id: string;
  key: string;
  title: string;
  spaceId: string;
  spaceName: string;
  dueDate: string;
  status: SpaceTask["status"];
  priority: SpaceTask["priority"];
}

async function calendarRequest<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const deviceHeaders = await readDeviceHeaders();
  for (const [key, value] of Object.entries(deviceHeaders)) {
    if (!headers.has(key)) headers.set(key, value);
  }
  return apiRequest<T>(path, { ...init, headers });
}

export const calendarAPI: CalendarApi = createCalendarApi(calendarRequest);
export const ownerPagesAPI: PagesApi = createPagesApi(calendarRequest);
const calendarTasksAPI = createTasksAPI(calendarRequest);

export async function listAssignedSpaceTasks(
  spaces: readonly { id: string; name: string }[],
  currentUserId: string,
): Promise<AssignedSpaceTaskItem[]> {
  if (!currentUserId || spaces.length === 0) return [];
  const results = await Promise.all(
    spaces.map(async (space) => {
      try {
        const res = await calendarTasksAPI.openTasks(space.id);
        return (res.tasks ?? [])
          .filter(
            (task) =>
              !task.archived_at && task.assignee_user_id === currentUserId && Boolean(task.due_on),
          )
          .map<AssignedSpaceTaskItem>((task) => ({
            id: task.id,
            key: task.key,
            title: task.title,
            spaceId: space.id,
            spaceName: space.name,
            dueDate: task.due_on!,
            status: task.status,
            priority: task.priority,
          }));
      } catch {
        return [] as AssignedSpaceTaskItem[];
      }
    }),
  );
  return results.flat();
}
