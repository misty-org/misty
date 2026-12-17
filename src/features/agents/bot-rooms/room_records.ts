// Orca BotGroupStore semantics with native, owner-scoped encrypted records.
// A room is a private Workbench document, never a Space channel or a chat thread.
import { z } from "zod";
import {
  assertDraftOwner,
  type DraftOwner,
} from "@/features/agents/conversations/ask/draft_records";
import { invoke } from "@/native/invoke";
import { localDraftId } from "@/shared/lib/agent_draft_route";

const botIds = z
  .array(z.string().min(1))
  .min(1)
  .max(8)
  .refine((ids) => new Set(ids).size === ids.length);
const summary = z.object({
  id: z.uuidv4(),
  revision: z.uuidv4(),
  savedAt: z.number(),
  name: z.string().trim().min(1).max(64),
  botIds,
});
const reply = z.object({
  id: z.string().min(1),
  name: z.string(),
  engine: z.enum(["codex", "claude", "gemini", "grok", "agy"]),
  phase: z.enum(["preparing", "running", "completed", "failed", "stopped"]),
  text: z.string(),
});
// References into this encrypted record only. Avoid storing private replies twice
// or recursively forwarding context from another request.
const reference = z.object({ turnId: z.uuidv4(), botId: z.string().min(1).optional() });
export type RoomReference = z.infer<typeof reference>;
const content = summary.pick({ botIds: true, name: true }).extend({
  mode: z.string(),
  turns: z.array(
    z.object({
      id: z.uuidv4(),
      prompt: z.string().min(1),
      history: z.array(reference).optional(),
      replies: z.array(reply).min(1).max(8),
    }),
  ),
});
const stored = summary
  .pick({ id: true, revision: true, savedAt: true })
  .extend({ text: z.string() });
export type RoomSummary = z.infer<typeof summary>;
export type RoomContent = z.infer<typeof content>;
export type Room = RoomSummary & RoomContent;
export type BotReply = z.infer<typeof reply>;

const failed =
  "Couldn’t access encrypted bot groups. Check your desktop version and local storage.";
const errors: Record<string, string> = {
  DRAFT_MISSING: "This bot group isn’t on this computer in the current Space.",
  DRAFT_SCOPE_CHANGED: "Reopen this group in its original account, profile and Space.",
  DRAFT_LENGTH: "This group has reached its 64 KiB limit. Start a new thread with these bots.",
  DRAFT_CONFLICT: "This group changed in another window. Reopen it before sending another request.",
  DRAFT_LIMIT: "You can keep up to 50 groups per Space on this computer.",
  DRAFT_SENSITIVE: "This group contains a possible credential and can’t be saved.",
};

type Operation =
  | { action: "list" }
  | { action: "read"; id: string }
  | { action: "create"; text: string }
  | { action: "update"; id: string; revision: string; text: string }
  | { action: "discard"; id: string; revision: string };
async function command(owner: DraftOwner, operation: Operation) {
  assertDraftOwner(owner);
  if (
    ("id" in operation && !localDraftId(operation.id)) ||
    ("revision" in operation && !localDraftId(operation.revision))
  )
    throw Error(errors.DRAFT_MISSING);
  const { account, profile, spaceId } = owner;
  let result: unknown;
  try {
    result = await invoke<unknown>("agent_bot_rooms", {
      owner: { account, profile, spaceId },
      operation,
    });
  } catch (error) {
    const key = error instanceof Error ? error.message : String(error);
    throw Error(Object.hasOwn(errors, key) ? errors[key] : failed);
  }
  assertDraftOwner(owner);
  return result;
}
function fromRecord(value: unknown, expected?: string): Room {
  try {
    const { text, ...meta } = stored.parse(value);
    if (expected && meta.id !== expected) throw Error(failed);
    return { ...meta, ...content.parse(JSON.parse(text)) };
  } catch {
    throw Error(failed);
  }
}
export const botRooms = {
  async list(owner: DraftOwner) {
    const rows = z
      .array(summary)
      .max(50)
      .safeParse(await command(owner, { action: "list" }));
    if (!rows.success) throw Error(failed);
    return rows.data;
  },
  async read(owner: DraftOwner, id: string) {
    return fromRecord(await command(owner, { action: "read", id }), id);
  },
  async save(owner: DraftOwner, details: RoomContent, prior?: Room) {
    const validated = content.safeParse(details);
    if (!validated.success) throw Error("Check the group name, members and replies before saving.");
    const text = JSON.stringify(validated.data);
    return fromRecord(
      await command(
        owner,
        prior
          ? { action: "update", id: prior.id, revision: prior.revision, text }
          : { action: "create", text },
      ),
      prior?.id,
    );
  },
  async discard(owner: DraftOwner, { id, revision }: Room) {
    await command(owner, { action: "discard", id, revision });
  },
};
