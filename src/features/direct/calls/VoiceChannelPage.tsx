import { useEffect, useRef, useState } from "react";
import { Volume2 } from "lucide-react";
import { ChannelHeader, ErrorState, FramedPage, PaneLoading } from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import { useSpaceConversations, watchVoicePresence } from "@/features/spaces";
import { useDirectUserId } from "@/features/direct/direct_account";
import { useCallStore } from "./call_store";
import { useCallSession } from "./call_session_store";
import { CallStageView } from "./CallView";
import { joinVoiceChannel } from "./voice_channels";

export function VoiceChannelPage({
  spaceId,
  channelId,
  workspaceTabId,
}: {
  spaceId: string;
  channelId: string;
  workspaceTabId?: string;
}) {
  const { conversations } = useSpaceConversations(spaceId);
  const name = conversations.find((item) => item.id === channelId)?.title ?? "Voice channel";
  const userId = useDirectUserId();
  const here = useCallStore(
    (state) =>
      state.active?.place.kind === "voice" &&
      state.active.place.spaceId === spaceId &&
      state.active.place.channelId === channelId,
  );
  const ready = useCallSession((state) => Boolean(state.controls));
  const [failed, setFailed] = useState(false);
  const joining = useRef(false);
  useEffect(() => watchVoicePresence(spaceId), [spaceId]);
  useWorkspaceViewTitle(workspaceTabId, name);

  const join = () => {
    if (!userId || joining.current) return;
    joining.current = true;
    setFailed(false);
    void joinVoiceChannel({ spaceId, channelId, name }, userId).finally(() => {
      joining.current = false;
      if (!useCallStore.getState().active) setFailed(true);
    });
  };
  useEffect(() => {
    if (!here) join();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [spaceId, channelId, userId]);

  return (
    <FramedPage header={<ChannelHeader icon={Volume2} name={name} />}>
      {here && ready ? (
        <CallStageView />
      ) : failed && !here ? (
        <ErrorState
          title="Couldn’t join"
          line={name}
          action={{ label: "Try again", variant: "secondary", onClick: join }}
        />
      ) : (
        <PaneLoading label="Joining the call" />
      )}
    </FramedPage>
  );
}
