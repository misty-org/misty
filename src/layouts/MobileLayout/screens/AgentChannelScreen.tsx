import { useEffect, useMemo, useState } from "react";
import { Laptop, SlidersHorizontal } from "lucide-react";
import {
  Badge,
  BottomSheet,
  BottomSheetBody,
  BottomSheetHeader,
  BottomSheetTitle,
  ChannelHeader,
  ChoiceList,
  FramedPage,
  IconButton,
  Text,
  notify,
  Separator,
  SafeArea,
} from "@misty/ui";
import {
  computerDevicesOf,
  installRemoteControlRealtime,
  mainComputerOf,
  useRemoteDevicesStore,
} from "@/features/account";
import { AgentAvatar } from "@/features/agents";
import {
  AgentChannelClosed,
  PersonOpenerContext,
  SpaceChat,
  hideChatMembers,
  loadSpaceMembers,
  useChatBar,
  useSpacesStore,
  type SpaceConversation,
  type SpaceMember,
} from "@/features/spaces";
import { chatMuteId } from "@/shared/lib/message_notices";
import { openMobilePlace } from "@/layouts/MobileLayout/mobile_navigation";
import { useSpaceAgent } from "@/layouts/MobileLayout/space_agents";

export function AgentChannelScreen({ conversation }: { conversation: SpaceConversation }) {
  const { agent } = useSpaceAgent(conversation.space_id, conversation.agent_id);
  const space = useSpacesStore((state) =>
    state.spaces.find((item) => item.id === conversation.space_id),
  );
  const members = useSpacesStore((state) => state.membersBySpace[conversation.space_id]);
  const devices = useRemoteDevicesStore((state) => state.devices);
  const loadDevices = useRemoteDevicesStore((state) => state.load);
  const [selectedHostId, setSelectedHostId] = useState("");
  const [hostSheetOpen, setHostSheetOpen] = useState(false);

  useEffect(() => {
    installRemoteControlRealtime();
    void loadDevices();
  }, [loadDevices]);

  useEffect(() => {
    if (!members) void loadSpaceMembers(conversation.space_id).catch(() => undefined);
  }, [members, conversation.space_id]);

  const computers = useMemo(() => computerDevicesOf(devices), [devices]);
  const activeHost = useMemo(() => {
    if (selectedHostId) {
      const picked = computers.find((c) => c.id === selectedHostId);
      if (picked) return picked;
    }
    return mainComputerOf(devices);
  }, [computers, devices, selectedHostId]);

  const bar = useChatBar({
    spaceId: conversation.space_id,
    conversationId: conversation.id,
    muteId: chatMuteId(conversation.space_id, conversation.id),
  });

  const openPerson = useMemo(
    () => (member: SpaceMember) => {
      hideChatMembers();
      openMobilePlace(
        { kind: "person", spaceId: conversation.space_id, userId: member.user_id },
        true,
      );
    },
    [conversation.space_id],
  );

  if (!conversation.readable) {
    return (
      <FramedPage
        toolbar={
          <ChannelHeader leading={<AgentAvatar agent={agent} face />} name={conversation.title} />
        }
      >
        <AgentChannelClosed projectName={conversation.project_name} />
      </FramedPage>
    );
  }

  const hostStatus = !activeHost
    ? "No computer signed in"
    : !activeHost.remote_control
      ? `${activeHost.name || "Computer"}, remote control off`
      : activeHost.online
        ? `Remote host: ${activeHost.name || "Computer"}`
        : `${activeHost.name || "Computer"} is asleep`;

  return (
    <SafeArea className="flex h-full min-h-0 flex-col overflow-hidden">
      <div className="flex shrink-0 items-center justify-between gap-2 px-3 py-1.5">
        <div className="flex min-w-0 items-center gap-1.5">
          <Laptop className="shrink-0" />
          <Text size="caption" tone="muted">
            {hostStatus}
          </Text>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {activeHost?.online && activeHost.remote_control ? <Badge>Online</Badge> : null}
          {computers.length > 0 ? (
            <IconButton label="Choose remote computer" onClick={() => setHostSheetOpen(true)}>
              <SlidersHorizontal />
            </IconButton>
          ) : null}
        </div>
      </div>

      <Separator />

      <div className="min-h-0 flex-1 overflow-hidden">
        <PersonOpenerContext.Provider value={openPerson}>
          <SpaceChat
            spaceId={conversation.space_id}
            spaceName={space?.name ?? ""}
            conversationId={conversation.id}
            searchedText={bar.searchedText}
            onCloseSearch={bar.closeSearch}
            actions={bar.actions}
            search={bar.search}
          />
        </PersonOpenerContext.Provider>
      </div>

      <BottomSheet open={hostSheetOpen} onOpenChange={setHostSheetOpen} detents={["content"]}>
        <BottomSheetHeader>
          <BottomSheetTitle>Remote execution host</BottomSheetTitle>
        </BottomSheetHeader>
        <BottomSheetBody>
          <ChoiceList
            label="Pick remote computer"
            selected={activeHost ? [activeHost.id] : []}
            onSelect={(id) => {
              setSelectedHostId(id);
              setHostSheetOpen(false);
              const picked = computers.find((c) => c.id === id);
              if (picked) notify({ message: `Using ${picked.name || "Computer"}` });
            }}
            options={computers.map((c) => ({
              value: c.id,
              label: `${c.name || "Computer"} (${c.online ? "Online" : "Asleep"}${c.is_main ? ", main" : ""})`,
            }))}
          />
        </BottomSheetBody>
      </BottomSheet>
    </SafeArea>
  );
}
