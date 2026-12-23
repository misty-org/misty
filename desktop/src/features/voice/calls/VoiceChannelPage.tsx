import { useEffect, useRef, useState } from "react";
import { Volume2 } from "lucide-react";
import {
  ChannelHeader,
  useHideTabBar,
  useTouch,
  ErrorState,
  FramedPage,
  lazyTool,
  ToolSuspense,
  PaneLoading,
} from "@misty/ui";
import { useWorkspaceViewShown, useWorkspaceViewTitle } from "@/features/app-windows";
import { useSpaceConversations, watchVoicePresence } from "@/features/spaces";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { useCallStore } from "@misty/work/calls/call_store";
import { useCallSession } from "./call_session_store";
import { joinVoiceChannel } from "@misty/work/calls/voice_channels";
import { VoiceLobby } from "./VoiceLobby";

const LazyCallStageView = lazyTool(() =>
  import("./CallView").then((module) => ({ default: module.CallStageView })),
);

export function VoiceChannelPage({
  spaceId,
  channelId,
  workspaceTabId,
}: {
  spaceId: string;
  channelId: string;
  workspaceTabId?: string;
}) {
  const touch = useTouch();
  useHideTabBar(touch);
  const { conversations } = useSpaceConversations(spaceId);
  const shown = useWorkspaceViewShown();
  const name = conversations.find((item) => item.id === channelId)?.title ?? "Voice channel";
  const userId = useSignedInUserId();
  const here = useCallStore(
    (state) =>
      state.active?.place.kind === "voice" &&
      state.active.place.spaceId === spaceId &&
      state.active.place.channelId === channelId,
  );
  const ready = useCallSession((state) => Boolean(state.controls));
  const fullscreen = useCallSession((state) => state.fullscreen);
  const [joining, setJoining] = useState(false);
  const [failed, setFailed] = useState(false);
  const joiningRef = useRef(false);
  const lastStart = useRef({ video: false, muted: false });

  useEffect(() => watchVoicePresence(spaceId), [spaceId]);
  useWorkspaceViewTitle(workspaceTabId, name);
  useEffect(() => {
    setFailed(false);
    setJoining(false);
    joiningRef.current = false;
  }, [spaceId, channelId]);

  const join = (start: { video: boolean; muted: boolean }) => {
    if (!shown || !userId || joiningRef.current) return;
    joiningRef.current = true;
    lastStart.current = start;
    setJoining(true);
    setFailed(false);
    void joinVoiceChannel({ spaceId, channelId, name }, userId, start).finally(() => {
      joiningRef.current = false;
      setJoining(false);
      if (!useCallStore.getState().active) setFailed(true);
    });
  };

  return (
    <FramedPage
      className={touch ? "pb-(--inset-bottom)" : undefined}
      toolbar={<ChannelHeader icon={Volume2} name={name} />}
    >
      {here && ready ? (
        fullscreen ? null : (
          <ToolSuspense label="Opening the call" what="the call">
            <LazyCallStageView />
          </ToolSuspense>
        )
      ) : joining || here ? (
        <PaneLoading label="Joining the call" />
      ) : failed ? (
        <ErrorState
          title="Couldn’t join"
          line={name}
          action={{
            label: "Try again",
            variant: "secondary",
            onClick: () => join(lastStart.current),
          }}
        />
      ) : shown ? (
        <VoiceLobby
          key={JSON.stringify([spaceId, channelId])}
          spaceId={spaceId}
          channelId={channelId}
          title={name}
          onJoin={join}
        />
      ) : null}
    </FramedPage>
  );
}
