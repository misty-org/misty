import type { ServerRequest } from "../conversation/conversations_api";
import { wireList, wireOf } from "../wire_fields";
import type {
  MemoryEventDetail,
  MemoryFact,
  MemoryFactPatch,
  MemoryGraphData,
  MemoryHit,
  MemoryPlaceKind,
  MemoryRefresh,
  MemoryRefreshPatch,
  PermissionDocument,
} from "./memory_types";

const send = (method: string, body: unknown = {}) => ({ method, body: JSON.stringify(body) });
const one = (kind: "facts" | "events", id: string) =>
  `/me/memory-${kind}/${encodeURIComponent(id)}`;
const space = (id: string) => `/spaces/${encodeURIComponent(id)}`;

/** Empty lists are left out of the server's JSON. */
function graphOf(value: unknown): MemoryGraphData {
  const raw = wireOf(value);
  return {
    ...(raw as unknown as MemoryGraphData),
    facts: wireList<MemoryGraphData["facts"][number]>(raw.facts).map((fact) => ({
      ...fact,
      subjects: fact.subjects ?? [],
      chats: fact.chats ?? [],
    })),
    events: wireList(raw.events),
    how_tos: wireList(raw.how_tos),
    now: wireList<MemoryGraphData["now"][number]>(raw.now).map((now) => ({
      ...now,
      uses: now.uses ?? [],
    })),
    offers: wireList(raw.offers),
  };
}

/** What agents remember: the brain of one Space, with what it holds and how it fills itself. */
export function createMemoryApi(request: ServerRequest) {
  return {
    graph: async (spaceId: string): Promise<MemoryGraphData> =>
      graphOf(await request<unknown>(`${space(spaceId)}/memory-graph`)),
    fact: (id: string) => request<MemoryFact>(one("facts", id)),
    updateFact: (id: string, patch: MemoryFactPatch) =>
      request<MemoryFact>(one("facts", id), send("PATCH", patch)),
    event: (id: string) => request<MemoryEventDetail>(one("events", id)),
    forget: (kind: "facts" | "events", id: string) =>
      request<void>(one(kind, id), { method: "DELETE" }),
    restore: (kind: "facts" | "events", id: string) =>
      request<void>(`${one(kind, id)}/restore`, send("POST")),
    recall: async (asked: string, spaceId: string, limit = 20): Promise<MemoryHit[]> =>
      (
        await request<{ hits?: MemoryHit[] }>(
          "/me/memory-recall",
          send("POST", { asked, limit, space_ids: [spaceId] }),
        )
      ).hits ?? [],
    refresh: () => request<MemoryRefresh>("/me/memory-refresh"),
    updateRefresh: (patch: MemoryRefreshPatch) =>
      request<MemoryRefresh>("/me/memory-refresh", send("PATCH", patch)),
    offer: (title: string, content: string, reason: string) =>
      request<void>("/me/memory-offers", send("POST", { title, content, reason })),
    answerOffer: (id: string, keep: boolean, spaceId: string) =>
      request<void>(
        `/me/memory-offers/${encodeURIComponent(id)}/answer`,
        send("POST", { keep, space_id: spaceId }),
      ),
    documents: async (spaceId: string): Promise<PermissionDocument[]> =>
      (
        (
          await request<{ documents?: PermissionDocument[] }>(
            `${space(spaceId)}/permission-documents`,
          )
        ).documents ?? []
      ).map((document) => ({ ...document, places: document.places ?? [] })),
    setPlace: (spaceId: string, kind: MemoryPlaceKind, placeId: string, remember: boolean) =>
      request<void>(
        `${space(spaceId)}/permission-documents`,
        send("PUT", { kind, place_id: placeId, remember }),
      ),
  };
}

export type MemoryApi = ReturnType<typeof createMemoryApi>;
