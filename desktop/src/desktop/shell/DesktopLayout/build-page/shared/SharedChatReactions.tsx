import { useState } from "react";
import { Download } from "lucide-react";
import {
  AddReactionButton,
  Button,
  ChannelReactions,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  MenuItem,
  ReactionChip,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces";
import { errorText, formatBytes } from "@/shared/lib/format";
import { reactionPicker } from "@/shared/lib/reactionPicker";
import type {
  SharedTurnAttachment,
  SharedTurnReaction,
} from "@misty/work/spaces/sharedWorkspaces";

const QUICK_REACTIONS = ["👍", "❤️", "🎉", "👀", "🚀", "😄"] as const;

export interface SharedChatReactionsProps {
  spaceId: string;
  userId: string;
  reactions: readonly SharedTurnReaction[];
  attachments?: readonly SharedTurnAttachment[];
  disabled?: boolean;
  onToggle(emoji: string): void | Promise<void>;
}

/**
 * Renders live emoji reaction pills, an emoji picker trigger, and downloadable Space file chips
 * directly beneath a shared workspace turn.
 */
export function SharedChatReactions({
  spaceId,
  userId,
  reactions,
  attachments,
  disabled = false,
  onToggle,
}: SharedChatReactionsProps) {
  const [downloadingId, setDownloadingId] = useState<string | null>(null);
  const Picker = reactionPicker();

  const downloadFile = async (attachment: SharedTurnAttachment) => {
    if (!attachment.id || downloadingId) return;
    setDownloadingId(attachment.id);
    try {
      await spacesAPI.downloadAttachment(spaceId, attachment.id, attachment.name);
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    } finally {
      setDownloadingId(null);
    }
  };

  const addTrigger = disabled ? undefined : Picker ? (
    <Picker side="top" align="start" onSelect={(emoji) => void onToggle(emoji)}>
      <AddReactionButton />
    </Picker>
  ) : (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <AddReactionButton />
      </DropdownMenuTrigger>
      <DropdownMenuContent side="top" align="start">
        {QUICK_REACTIONS.map((emoji) => (
          <MenuItem key={emoji} label={emoji} onSelect={() => void onToggle(emoji)} />
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );

  const downloadable = (attachments ?? []).filter((item) => Boolean(item.id));
  if (!reactions.length && !downloadable.length && disabled) return null;

  return (
    <div className="mx-auto mt-1 flex w-full max-w-209 flex-col gap-1.5 px-4">
      {downloadable.length ? (
        <div className="flex min-w-0 flex-col items-start gap-1">
          {downloadable.map((attachment) => (
            <Button
              key={attachment.id}
              size="sm"
              variant="quiet"
              icon={Download}
              disabled={downloadingId === attachment.id}
              onClick={() => void downloadFile(attachment)}
            >
              {attachment.size > 0
                ? `${attachment.name} (${formatBytes(attachment.size)})`
                : attachment.name}
            </Button>
          ))}
        </div>
      ) : null}
      <ChannelReactions add={addTrigger}>
        {reactions.map((item) => (
          <ReactionChip
            key={item.emoji}
            emoji={item.emoji}
            count={item.count}
            mine={Boolean(item.reacted_by_me || item.user_ids.includes(userId))}
            disabled={disabled}
            onToggle={() => void onToggle(item.emoji)}
          />
        ))}
      </ChannelReactions>
    </div>
  );
}
