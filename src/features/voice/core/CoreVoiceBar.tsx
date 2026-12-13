import { Mic, MicOff, Volume2, VolumeX } from "lucide-react";
import { Button, IconButton, Text } from "@misty/ui";
import { useCoreVoiceStore } from "./core_voice_store";

export function CoreVoiceBar({
  channelId,
  myUserId,
  nameOf,
  onToggleTalk,
}: {
  channelId: string;
  myUserId: string;
  nameOf: (userId: string) => string;
  onToggleTalk: () => void;
}) {
  const status = useCoreVoiceStore(
    (s) =>
      s.byChannel[channelId] ?? {
        state: "deafened" as const,
        holderUserId: null,
        queuedUserIds: [],
      },
  );
  const busy = useCoreVoiceStore((s) => s.busyNotice);
  const mutedForMe = useCoreVoiceStore((s) => s.mutedForMe);
  const setMutedForMe = useCoreVoiceStore((s) => s.setMutedForMe);

  const iHoldTurn = status.holderUserId === myUserId;
  const iAmQueued = status.queuedUserIds.includes(myUserId);
  const holderName = status.holderUserId ? nameOf(status.holderUserId) : "";

  const statusLine =
    status.state === "deafened"
      ? "Core is deafened"
      : status.state === "listening"
        ? `Core is listening to ${iHoldTurn ? "you" : holderName}`
        : status.state === "thinking"
          ? "Core is thinking"
          : "Core is speaking";

  const busyLine =
    !iHoldTurn && (iAmQueued || (busy && busy.channelId === channelId))
      ? `${holderName || nameOf(busy?.holderUserId ?? "")} is talking to Core, you're next`
      : null;

  const buttonLabel =
    iHoldTurn && status.state === "speaking"
      ? "Stop Core"
      : iHoldTurn && status.state === "listening"
        ? "Done talking"
        : "Talk to Core";

  return (
    <div className="flex items-center justify-between gap-2 border-t border-border/60 bg-muted/20 px-3 py-1.5">
      <div className="flex min-w-0 items-center gap-2">
        <span
          className={
            status.state === "deafened"
              ? "size-2 shrink-0 rounded-full bg-muted-foreground/40"
              : status.state === "listening"
                ? "size-2 shrink-0 rounded-full bg-green-500"
                : "size-2 shrink-0 rounded-full bg-blue-500"
          }
          aria-hidden
        />
        <Text size="meta" weight="medium" className="min-w-0 flex-1">
          {busyLine ?? statusLine}
        </Text>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <Button
          type="button"
          size="sm"
          variant={iHoldTurn ? "primary" : "secondary"}
          icon={iHoldTurn && status.state === "listening" ? MicOff : Mic}
          onClick={onToggleTalk}
        >
          {buttonLabel}
        </Button>
        <IconButton
          label={mutedForMe ? "Unmute Core for yourself" : "Mute Core for yourself"}
          onClick={() => setMutedForMe(!mutedForMe)}
        >
          {mutedForMe ? <VolumeX /> : <Volume2 />}
        </IconButton>
      </div>
    </div>
  );
}
