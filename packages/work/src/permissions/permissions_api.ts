import type { ServerRequest } from "../conversation/conversations_api";
import { canonicalJson, DOMAIN_PERMISSIONS } from "../devices/signed_records";
import type { MemoryPlaceKind } from "../memory/memory_types";
import {
  isSpacePage,
  openRules,
  rulesOf,
  type PageRules,
  type PermissionDocument,
  type RulePage,
  type SpacePage,
} from "./page_rules";

/** The Space event and the account event that say what agents may do has changed. */
export const permissionsTopic = "permissions";

export { DOMAIN_PERMISSIONS };

/** What the owner's device signs, so no computer follows rules the owner didn't set. */
export const permissionsSignPayload = (page: RulePage, revision: number, rules: PageRules) =>
  canonicalJson({ page, revision, rules });

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });
const spaceDocuments = (spaceId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/permission-documents`;
const ownDocuments = "/me/permission-documents";

type RawDocument = Omit<PermissionDocument, "rules"> & { rules?: unknown };

const documentOf = (raw: RawDocument, spaceId: string): PermissionDocument => ({
  ...raw,
  space_id: raw.space_id ?? spaceId,
  revision: raw.revision ?? 0,
  can_edit: raw.can_edit === true,
  places: raw.places ?? [],
  updated_by: raw.updated_by ?? "",
  updated_at: raw.updated_at ?? "",
  shared: raw.shared ?? "",
  own: raw.own ?? "",
  never: raw.never ?? "",
  text: raw.text ?? "",
  rules: rulesOf(
    raw.page,
    raw.rules,
    !spaceId && isSpacePage(raw.page) ? openRules(raw.page) : undefined,
  ),
});

/** What agents may do on each page, and what they may remember from it. */
export function createPermissionsApi(request: ServerRequest) {
  const list = async (path: string, spaceId: string) =>
    ((await request<{ documents?: RawDocument[] }>(path)).documents ?? []).map((raw) =>
      documentOf(raw, spaceId),
    );
  return {
    ofSpace: (spaceId: string) => list(spaceDocuments(spaceId), spaceId),
    mine: (spaceId?: string) =>
      list(spaceId ? `${ownDocuments}?space_id=${encodeURIComponent(spaceId)}` : ownDocuments, ""),
    changeSpace: async (spaceId: string, page: SpacePage, revision: number, rules: PageRules) =>
      documentOf(
        await request<RawDocument>(
          `${spaceDocuments(spaceId)}/${page}`,
          send("PATCH", { revision, rules }),
        ),
        spaceId,
      ),
    changeMine: async (
      page: RulePage,
      change: {
        revision: number;
        rules: PageRules;
        signature: string;
        signed_by_device_id: string;
      },
    ) => documentOf(await request<RawDocument>(`${ownDocuments}/${page}`, send("PUT", change)), ""),
    /** Whether agents may remember what one channel, team or page says. */
    remember: (spaceId: string, kind: MemoryPlaceKind, placeId: string, remember: boolean) =>
      request<void>(spaceDocuments(spaceId), send("PUT", { kind, place_id: placeId, remember })),
  };
}

export type PermissionsApi = ReturnType<typeof createPermissionsApi>;
