import { useEffect, useRef, useState } from "react";
import { MessageSquare, Pencil, Volume2, X } from "lucide-react";
import {
  Button,
  ChannelHeader,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  Input,
  lazyTool,
  notify,
  PaneLoading,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Text,
  ToolSuspense,
  type FramedPageColumn,
} from "@misty-ui/desktop";
import { useWorkspaceViewShown, useWorkspaceViewTitle } from "@/features/app-windows";
import {
  spacesAPI,
  useSpaceConversations,
  useSpacesStore,
  watchVoicePresence,
} from "@/features/spaces";
import { SpaceChatEntry } from "@/features/spaces/spaceScreens";
import { useSignedInUserId } from "@/shared/lib/signedInAccount";
import { useCallStore } from "@misty/work/calls/callStore";
import { useCallSession } from "./callSessionStore";
import { joinVoiceChannel } from "@misty/work/calls/voiceChannels";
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
  const { conversations, upsert } = useSpaceConversations(spaceId);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const shown = useWorkspaceViewShown();
  const channel = conversations.find((item) => item.id === channelId);
  const name = channel?.title ?? "Voice channel";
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
  const [chatOpen, setChatOpen] = useState(false);
  const [statusOpen, setStatusOpen] = useState(false);
  const [statusDraft, setStatusDraft] = useState(channel?.voice_status ?? "");
  const joiningRef = useRef(false);
  const lastStart = useRef({ video: false, muted: false });

  useEffect(() => watchVoicePresence(spaceId), [spaceId]);
  useWorkspaceViewTitle(workspaceTabId, name);
  useEffect(() => {
    setFailed(false);
    setJoining(false);
    joiningRef.current = false;
  }, [spaceId, channelId]);
  useEffect(() => {
    setStatusDraft(channel?.voice_status ?? "");
  }, [channel?.voice_status, channelId]);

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

  const commitStatus = async (nextRaw: string) => {
    const next = nextRaw.trim();
    const prev = channel?.voice_status ?? "";
    setStatusOpen(false);
    if (next === prev) return;
    try {
      const updated = await spacesAPI.setVoiceChannelStatus(spaceId, channelId, next);
      upsert(updated);
      notify({
        message: next ? "Channel status updated." : "Channel status cleared.",
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .setVoiceChannelStatus(spaceId, channelId, prev)
              .then(upsert)
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      setStatusDraft(prev);
      notify({
        message: error instanceof Error ? error.message : "Could not update channel status.",
        tone: "error",
      });
    }
  };

  const chatColumn: FramedPageColumn | null = chatOpen
    ? {
        id: "voice-chat",
        label: "Resize voice channel chat",
        width: 360,
        narrow: "cover",
        touch: "push",
        onClose: () => setChatOpen(false),
        header: (
          <FramedBar
            start={
              <Text as="h2" size="control" weight="semibold" tone="bright">
                Channel chat
              </Text>
            }
          >
            <IconButton label="Close channel chat" onClick={() => setChatOpen(false)}>
              <X />
            </IconButton>
          </FramedBar>
        ),
        content: (
          <SpaceChatEntry
            panel
            spaceId={spaceId}
            spaceName={space?.name ?? "Space"}
            conversationId={channelId}
          />
        ),
      }
    : null;

  return (
    <FramedPage
      autoSaveId={`voice-channel:${channelId}`}
      end={chatColumn}
      toolbar={
        <ChannelHeader
          icon={Volume2}
          name={name}
          topic={channel?.voice_status || undefined}
          end={
            <div className="flex items-center gap-1">
              <Popover open={statusOpen} onOpenChange={setStatusOpen}>
                <PopoverTrigger asChild>
                  <Button type="button" variant="quiet" size="sm" icon={Pencil}>
                    {channel?.voice_status ? "Edit status" : "Set status"}
                  </Button>
                </PopoverTrigger>
                <PopoverContent align="end">
                  <form
                    className="flex w-72 flex-col gap-2 p-1"
                    onSubmit={(event) => {
                      event.preventDefault();
                      void commitStatus(statusDraft);
                    }}
                  >
                    <Text size="meta" weight="medium" tone="bright">
                      Voice channel status
                    </Text>
                    <Input
                      autoFocus
                      maxLength={120}
                      placeholder="What are you talking about?"
                      value={statusDraft}
                      onChange={(event) => setStatusDraft(event.target.value)}
                      onBlur={() => void commitStatus(statusDraft)}
                    />
                    {channel?.voice_status ? (
                      <div className="flex justify-end">
                        <Button
                          type="button"
                          variant="quiet"
                          size="sm"
                          onClick={() => {
                            setStatusDraft("");
                            void commitStatus("");
                          }}
                        >
                          Clear status
                        </Button>
                      </div>
                    ) : null}
                  </form>
                </PopoverContent>
              </Popover>
              <IconButton
                label={chatOpen ? "Hide channel chat" : "Open channel chat"}
                aria-pressed={chatOpen}
                onClick={() => setChatOpen((open) => !open)}
              >
                <MessageSquare />
              </IconButton>
            </div>
          }
        />
      }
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
