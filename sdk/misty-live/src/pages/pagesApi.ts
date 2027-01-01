import type { ServerRequest } from "../conversation/conversationsApi";
import { wireList, wireMaybe, wireOf, wireText } from "@misty/core/wireFields";
import type { OwnerPageRecord, PageSourceRef } from "./pageTypes";

export interface ListOwnerPagesParams {
  botId?: string;
  jobId?: string;
  includeTrash?: boolean;
  limit?: number;
}

export interface CreateOwnerPageInput {
  title: string;
  body: string;
  sources?: PageSourceRef[];
  not_checked?: string[];
  calendar_event_id?: string;
  origin?: OwnerPageRecord["origin"];
  source_detail?: string;
  bot_id?: string;
  job_id?: string;
}

export interface UpdateOwnerPageInput {
  title?: string;
  body?: string;
  sources?: PageSourceRef[];
  not_checked?: string[];
  revision: number;
}

export interface AddPageToLibraryResult {
  page: OwnerPageRecord;
  artifact?: { id: string; space_id?: string; name?: string };
  artifact_id: string;
  space_id: string;
}

const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

function buildQuery(params: Record<string, string | number | boolean | undefined> = {}): string {
  const parts = Object.entries(params)
    .filter(([, value]) => value !== undefined && value !== "" && value !== false)
    .map(([key, value]) => `${key}=${encodeURIComponent(String(value))}`);
  return parts.length > 0 ? `?${parts.join("&")}` : "";
}

const basePath = "/me/pages";
const pagePath = (pageId: string) => `${basePath}/${encodeURIComponent(pageId)}`;

export function ownerPageOf(value: unknown): OwnerPageRecord {
  const raw = wireOf(value);
  return {
    ...(raw as OwnerPageRecord),
    bot_id: wireText(raw.bot_id),
    job_id: wireText(raw.job_id),
    sources: wireList(raw.sources, raw.sources_json),
    not_checked: wireList(raw.not_checked, raw.not_checked_json),
    source_detail: wireText(raw.source_detail),
    published_artifact_id: wireText(raw.published_artifact_id),
    published_space_id: wireText(raw.published_space_id),
    trashed_at: wireMaybe(raw.trashed_at),
  };
}

/** Typed HTTP client for private owner Markdown pages and explicit "Add to Library". */
export function createPagesApi(request: ServerRequest) {
  return {
    list: async (params?: ListOwnerPagesParams): Promise<OwnerPageRecord[]> => {
      const res = await request<{ pages?: unknown[] }>(
        `${basePath}${buildQuery({
          bot_id: params?.botId,
          job_id: params?.jobId,
          include_trashed: params?.includeTrash,
          limit: params?.limit,
        })}`,
      );
      return (res.pages ?? []).map(ownerPageOf);
    },

    get: async (pageId: string): Promise<OwnerPageRecord> =>
      ownerPageOf(await request<unknown>(pagePath(pageId))),

    create: async (input: CreateOwnerPageInput): Promise<OwnerPageRecord> => {
      const { sources, not_checked, ...rest } = input;
      return ownerPageOf(
        await request<unknown>(
          basePath,
          send("POST", {
            ...rest,
            ...(sources !== undefined ? { sources_json: sources } : {}),
            ...(not_checked !== undefined ? { not_checked_json: not_checked } : {}),
          }),
        ),
      );
    },

    update: async (pageId: string, input: UpdateOwnerPageInput): Promise<OwnerPageRecord> => {
      const { sources, not_checked, revision, ...rest } = input;
      return ownerPageOf(
        await request<unknown>(
          pagePath(pageId),
          send("PATCH", {
            ...rest,
            expected_revision: revision,
            ...(sources !== undefined ? { sources_json: sources } : {}),
            ...(not_checked !== undefined ? { not_checked_json: not_checked } : {}),
          }),
        ),
      );
    },

    trash: async (pageId: string): Promise<void> => {
      await request<unknown>(`${pagePath(pageId)}/trash`, send("POST", {}));
    },

    restore: async (pageId: string): Promise<OwnerPageRecord> =>
      ownerPageOf(await request<unknown>(`${pagePath(pageId)}/restore`, send("POST", {}))),

    /** Publishes a private owner page into a Space Library (always an explicit owner action). */
    addToLibrary: async (
      pageId: string,
      input: { space_id: string; name?: string },
    ): Promise<AddPageToLibraryResult> => {
      const res = await request<{
        page: OwnerPageRecord;
        artifact?: { id: string; space_id?: string; name?: string };
        artifact_id?: string;
        space_id?: string;
      }>(`${pagePath(pageId)}/add-to-library`, send("POST", input));
      return {
        page: ownerPageOf(res.page),
        ...(res.artifact ? { artifact: res.artifact } : {}),
        artifact_id: res.artifact_id ?? res.artifact?.id ?? "",
        space_id:
          res.space_id ?? res.artifact?.space_id ?? res.page?.published_space_id ?? input.space_id,
      };
    },
  };
}

export type PagesApi = ReturnType<typeof createPagesApi>;
