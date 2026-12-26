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
