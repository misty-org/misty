import type { SpaceAnalytics, SpaceCalendarEvent, SpaceMessage } from "./messageTypes";
import type { SpaceRequest } from "./spaceRequest";

export interface CreateSpaceEventInput {
  conversation_id?: string;
  title: string;
  description?: string;
  location?: string;
  starts_at: string;
  ends_at?: string;
}

export function createSpaceCommunityAPI(request: SpaceRequest) {
  return {
    spaceEvents: (spaceId: string) =>
      request<{ events: SpaceCalendarEvent[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/events`,
      ).then((res) => res.events ?? []),
    createSpaceEvent: (spaceId: string, input: CreateSpaceEventInput) =>
      request<{ message: SpaceMessage }>(`/spaces/${encodeURIComponent(spaceId)}/events`, {
        method: "POST",
        body: JSON.stringify(input),
      }).then((res) => res.message),
    rsvpSpaceEvent: (spaceId: string, eventId: string, status: "going" | "maybe" | "declined") =>
      request<{ event: SpaceCalendarEvent }>(
        `/spaces/${encodeURIComponent(spaceId)}/events/${encodeURIComponent(eventId)}/rsvp`,
        { method: "PUT", body: JSON.stringify({ status }) },
      ).then((res) => res.event),
    deleteSpaceEvent: (spaceId: string, eventId: string) =>
      request<void>(
        `/spaces/${encodeURIComponent(spaceId)}/events/${encodeURIComponent(eventId)}`,
        { method: "DELETE" },
      ),
    spaceAnalytics: (spaceId: string) =>
      request<SpaceAnalytics>(`/spaces/${encodeURIComponent(spaceId)}/analytics`),
  };
}
