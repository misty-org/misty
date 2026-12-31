import { ComposerAttachmentPreview, notify } from "@misty-ui/desktop";
import { classifyAttachment } from "@misty/work/spaces/attachmentKinds";
import type { MessageAttachment, SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useAttachmentBlob } from "@/features/spaces/chat/components/attachmentBlobCache";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  channelNoticeKey,
  isOverrideMuted,
  setTargetMuted,
  type MessageNoticePrefs,
} from "@/shared/lib/messageNotices";
import type { SpaceChatDraft } from "./useSpaceChatDraft";

export const MAX_MESSAGE_LENGTH = 3000;

export const FORMATTING_PATTERN =
  /```|\*\*[^*\n]+\*\*|__[^_\n]+__|~~[^~\n]+~~|\|\|[^|\n]+\|\||`[^`\n]+`|(^|\n)(#{1,3}\s|>\s|-\s|\d+\.\s)|<t:\d+(?::[tTdDfFR])?>/;

export function applySelectionWrap(
  area: HTMLTextAreaElement | null,
  fallback: { start: number; end: number },
  current: string,
  before: string,
  after: string,
  placeholder: string,
): { next: string; start: number; end: number } {
  const start = area?.selectionStart ?? fallback.start;
  const end = area?.selectionEnd ?? fallback.end;
  const picked = current.slice(start, end) || placeholder;
  const next = `${current.slice(0, start)}${before}${picked}${after}${current.slice(end)}`;
  const nextStart = start + before.length;
  return { next, start: nextStart, end: nextStart + picked.length };
}

export function applyLinePrefix(
  area: HTMLTextAreaElement | null,
  fallback: { start: number; end: number },
  current: string,
  prefix: string,
): { next: string; start: number; end: number } {
  const start = area?.selectionStart ?? fallback.start;
  const end = area?.selectionEnd ?? fallback.end;
  const formatted = current
    .slice(start, end)
    .split("\n")
    .map((line) => `${prefix}${line}`)
    .join("\n");
  return {
    next: `${current.slice(0, start)}${formatted}${current.slice(end)}`,
    start,
    end: start + formatted.length,
  };
}

export function parseDurationToMs(raw: string): number | null {
  const m = raw
    .trim()
    .toLowerCase()
    .match(/^(\d+)\s*(m|min|mins|h|hr|hrs|d|day|days)$/);
  if (!m) return null;
  const amount = Number(m[1]);
  const unit = m[2] ?? "";
  if (!Number.isFinite(amount) || amount <= 0) return null;
  if (unit.startsWith("m")) return amount * 60_000;
  if (unit.startsWith("h")) return amount * 60 * 60_000;
  if (unit.startsWith("d")) return amount * 24 * 60 * 60_000;
  return null;
}

export function runComposerSlashCommand(opts: {
  command: string;
  rawArgs: string;
  spaceId: string;
  conversationId?: string;
  draft: SpaceChatDraft;
  notices: MessageNoticePrefs;
  remindTarget?: SpaceMessage;
  onStartCall?: () => void;
  hasSchedule: boolean;
  focusEnd: () => void;
  openPoll: (initialQuestion: string) => void;
  openTimestamp: () => void;
  openSchedule: () => void;
  openRemind: (note: string) => void;
}): boolean {
  const cmd = opts.command.toLowerCase();
  const args = opts.rawArgs.trim();
  if (cmd === "poll") {
    opts.draft.setText("");
    opts.openPoll(args);
    return true;
  }
  if (cmd === "mute") {
    opts.draft.setText("");
    const key = channelNoticeKey(opts.spaceId, opts.conversationId ?? "");
    const currentlyMuted = isOverrideMuted(opts.notices.overrides?.[key]);
    setTargetMuted(key, !currentlyMuted, "this channel");
    return true;
  }
  if (cmd === "call") {
    opts.draft.setText("");
    if (opts.onStartCall) {
      opts.onStartCall();
    } else {
      notify({ message: "Voice calls are not available in this view.", tone: "error" });
    }
    return true;
  }
  if (cmd === "time") {
    opts.draft.setText("");
    opts.openTimestamp();
    return true;
  }
  if (cmd === "schedule") {
    opts.draft.setText(args);
    if (opts.hasSchedule) {
      opts.openSchedule();
    } else {
      notify({ message: "Scheduling is not available here.", tone: "error" });
    }
    return true;
  }
  if (cmd === "silent") {
    opts.draft.setText(args ? `@silent ${args}` : "@silent ");
    opts.focusEnd();
    return !args;
  }
  if (cmd === "remind") {
    opts.draft.setText("");
    if (!opts.remindTarget) {
      notify({
        message: "Send a message in this channel before setting a reminder.",
        tone: "error",
      });
      return true;
    }
    const parts = args.split(/\s+/).filter(Boolean);
    const parsedMs = parts[0] ? parseDurationToMs(parts[0]) : null;
    if (parsedMs) {
      const noteText = parts.slice(1).join(" ").slice(0, 200);
      void spacesAPI
        .createReminder({
          space_id: opts.spaceId,
          message_id: opts.remindTarget.id,
          remind_at: new Date(Date.now() + parsedMs).toISOString(),
          note: noteText || undefined,
        })
        .then((created) => {
          notify({
            message: "Reminder set.",
            action: {
              label: "Undo",
              onSelect: () => {
                void spacesAPI.deleteReminder(created.id).catch(() => undefined);
              },
            },
          });
        })
        .catch((error) => {
          notify({
            message: error instanceof Error ? error.message : "Could not set reminder.",
            tone: "error",
          });
        });
      return true;
    }
    opts.openRemind(args.slice(0, 200));
    return true;
  }
  return false;
}

export function PendingAttachmentChip(props: {
  spaceId: string;
  attachment: MessageAttachment;
  localPreviewUrl?: string;
  onUpdate(patch: { display_name?: string; alt_text?: string; spoiler?: boolean }): void;
  onRemove(): void;
}) {
  const kind = classifyAttachment(props.attachment.display_name, props.attachment.mime_type);
  const needsRemotePreview = !props.localPreviewUrl && (kind === "image" || kind === "gif");
  const remote = useAttachmentBlob(props.spaceId, props.attachment.id, needsRemotePreview);
  return (
    <ComposerAttachmentPreview
      name={props.attachment.display_name}
      previewUrl={props.localPreviewUrl || remote.url}
      altText={props.attachment.alt_text}
      spoiler={props.attachment.spoiler}
      onUpdate={props.onUpdate}
      onRemove={props.onRemove}
    />
  );
}

export function extractClipboardFiles(clipboard: DataTransfer | null): File[] {
  if (!clipboard) return [];
  const collected: File[] = [];
  if (clipboard.items) {
    for (const item of Array.from(clipboard.items)) {
      if (item.kind !== "file") continue;
      const raw = item.getAsFile();
      if (!raw) continue;
      if (raw.name && raw.name !== "image.png") {
        collected.push(raw);
      } else {
        const ext = (raw.type.split("/")[1] || "png").replace(/[^a-z0-9]/gi, "").toLowerCase();
        const stamp = new Date().toISOString().replace(/[:.]/g, "-").slice(0, 19);
        collected.push(new File([raw], `pasted-${stamp}.${ext || "png"}`, { type: raw.type }));
      }
    }
  }
  if (collected.length === 0 && clipboard.files?.length) {
    for (const file of Array.from(clipboard.files)) collected.push(file);
  }
  return collected;
}
