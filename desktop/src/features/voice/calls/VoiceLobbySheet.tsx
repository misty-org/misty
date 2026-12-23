import { useEffect, useState } from "react";
import { Volume2 } from "lucide-react";
import {
  BottomSheet,
  BottomSheetHeader,
  BottomSheetTitle,
  ToolSuspense,
  lazyTool,
} from "@misty/ui";
import { watchVoicePresence } from "@/features/spaces";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { useCallStore } from "@misty/work/calls/call_store";
import { joinVoiceChannel, type VoiceChannel } from "@misty/work/calls/voice_channels";

const VoiceLobby = lazyTool(() =>
  import("./VoiceLobby").then((module) => ({ default: module.VoiceLobby })),
);

export function VoiceLobbySheet({
  channel,
  open,
  onOpenChange,
  onJoined,
}: {
  channel: VoiceChannel;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onJoined: () => void;
}) {
  const userId = useSignedInUserId();
  const [joining, setJoining] = useState(false);

  useEffect(() => {
    if (open) return watchVoicePresence(channel.spaceId);
  }, [open, channel.spaceId]);

  const join = (start: { video: boolean; muted: boolean }) => {
    if (!userId) return;
    setJoining(true);
    void joinVoiceChannel(channel, userId, start).finally(() => {
      setJoining(false);
      const place = useCallStore.getState().active?.place;
      if (place?.kind !== "voice" || place.channelId !== channel.channelId) return;
      onOpenChange(false);
      onJoined();
    });
  };

  return (
    <BottomSheet open={open} onOpenChange={onOpenChange} label={channel.name}>
      <BottomSheetHeader>
        <Volume2 aria-hidden="true" />
        <BottomSheetTitle>{channel.name}</BottomSheetTitle>
      </BottomSheetHeader>
      <ToolSuspense label="Opening the lobby" what="the lobby">
        <VoiceLobby
          spaceId={channel.spaceId}
          channelId={channel.channelId}
          joining={joining}
          onJoin={join}
        />
      </ToolSuspense>
    </BottomSheet>
  );
}
