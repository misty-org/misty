// T3 Code composerDraftStore persistence (3230a8a3, MIT © 2026 T3 Tools Inc.)
// with native encrypted records instead of a server thread or browser storage.
import {
  isAPISessionTransitioning,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import { threadPromptLengthError } from "@/features/agents/channel-threads/thread_body";
import { invoke } from "@/native/invoke";
import { agentDraftPath, localDraftId } from "@/shared/lib/agent_draft_route";
import { requestOpenRoute } from "@/shared/lib/open_route";

export type DraftOwner = { account: string; profile: string; spaceId: string; generation: number };
export type LocalDraft = { id: string; revision: string; text: string; savedAt: number };
export type LocalDraftPreview = { id: string; preview: string; savedAt: number };

const failure = "Couldn’t access encrypted drafts. Update the desktop app or check device storage.";
const errors: Record<string, string> = {
  DRAFT_SCOPE_CHANGED: "Reopen this draft in its original account, profile and Space.",
  DRAFT_MISSING: "This draft is unavailable in this Space on this device.",
  DRAFT_CONFLICT: "This draft changed in another window. Save a copy to keep your edits.",
  DRAFT_LIMIT: "You can keep up to 50 local drafts in this Space. Discard one to make room.",
  DRAFT_SENSITIVE: "Remove credentials from the prompt before saving it.",
  DRAFT_LENGTH: "Write a prompt of up to 64 KiB.",
};
export function currentDraftOwner(): DraftOwner {
  return {
    account: readAPIAccountId(),
    generation: readAPISessionGeneration(),
    profile: currentProfile().id,
    spaceId: spaceWindow().spaceId ?? "",
  };
}
export function assertDraftOwner(owner: DraftOwner) {
  const current = currentDraftOwner();
  if (
    !owner.account ||
    !owner.profile ||
    !owner.spaceId ||
    isAPISessionTransitioning() ||
    owner.account !== current.account ||
    owner.generation !== current.generation ||
    owner.profile !== current.profile ||
    owner.spaceId !== current.spaceId
  )
    throw Error(errors.DRAFT_SCOPE_CHANGED);
}
type Operation =
  | { action: "list" }
  | { action: "read"; id: string }
  | { action: "create"; text: string }
  | { action: "update"; id: string; revision: string; text: string }
  | { action: "discard"; id: string; revision: string };
async function run(owner: DraftOwner, operation: Operation): Promise<unknown> {
  assertDraftOwner(owner);
  if ("id" in operation && !localDraftId(operation.id)) throw Error(errors.DRAFT_MISSING);
  if ("revision" in operation && !localDraftId(operation.revision))
    throw Error(errors.DRAFT_MISSING);
  if ("text" in operation) {
    if (!operation.text.trim()) throw Error(errors.DRAFT_LENGTH);
    const issue = threadPromptLengthError(operation.text);
    if (issue) throw Error(issue);
  }
  const { account, profile, spaceId } = owner;
  let result;
  try {
    result = await invoke<unknown>("agent_local_drafts", {
      owner: { account, profile, spaceId },
      operation,
    });
  } catch (error) {
    // No host traces, raw prompts or keychain details in the UI.
    const code = error instanceof Error ? error.message : String(error);
    throw Error(Object.hasOwn(errors, code) ? errors[code] : failure);
  }
  assertDraftOwner(owner);
  return result;
}

function record(input: unknown): LocalDraft {
  const row = input as Partial<LocalDraft> | null;
  if (
    !row ||
    !localDraftId(row.id) ||
    !localDraftId(row.revision) ||
    typeof row.text !== "string" ||
    !Number.isFinite(row.savedAt)
  )
    throw Error(failure);
  return row as LocalDraft;
}

export const localDrafts = {
  async list(owner: DraftOwner): Promise<LocalDraftPreview[]> {
    const rows = await run(owner, { action: "list" });
    if (
      !Array.isArray(rows) ||
      rows.length > 50 ||
      rows.some(
        (row) =>
          !row ||
          !localDraftId(row.id) ||
          !Number.isFinite(row.savedAt) ||
          typeof row.preview !== "string",
      )
    )
      throw Error(failure);
    return rows;
  },
  async read(owner: DraftOwner, id: string) {
    const row = record(await run(owner, { action: "read", id }));
    if (row.id !== id) throw Error(failure);
    return row;
  },
  async save(owner: DraftOwner, text: string, previous?: LocalDraft) {
    const row = record(
      await run(
        owner,
        previous
          ? { action: "update", id: previous.id, revision: previous.revision, text }
          : { action: "create", text },
      ),
    );
    if (row.text !== text || (previous && row.id !== previous.id)) throw Error(failure);
    return row;
  },
  async discard(owner: DraftOwner, previous: LocalDraft) {
    const result = await run(owner, {
      action: "discard",
      id: previous.id,
      revision: previous.revision,
    });
    if (result !== null) throw Error(failure);
  },
};
export async function saveAndShowLocalDraft(
  owner: DraftOwner,
  text: string,
  checkOwner: () => void,
) {
  checkOwner();
  const saved = await localDrafts.save(owner, text);
  checkOwner();
  assertDraftOwner(owner);
  requestOpenRoute(agentDraftPath(saved.id), true);
}
