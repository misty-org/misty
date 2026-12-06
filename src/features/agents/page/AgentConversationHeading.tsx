import { Share2, Wrench } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { AgentProfile } from "@/shared/schemas";
import {
  ChannelHeader,
  cn,
  FramedBar,
  MenuItem,
  MenuSeparator,
  profileIcons,
  windowToolbarClass,
} from "@misty/ui";
import { chatMoreItem } from "@/shared/hooks/ChatBarItems";
import { AgentConversationActions } from "@/features/agents/conversations/view/AgentConversationActions";
import { useConversationActions } from "@/features/agents/conversations/view/UseConversationActions";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { AgentIdentity } from "@/features/agents/personal/AgentIdentity";
import { useContextPanel } from "@/features/agents/context-panel/context_panel_store";
import { useRailShown } from "@/features/agents/context-panel/rail_layout_store";
import { ShareChatDialog } from "@/features/agents/snapshots/ShareChatDialog";

function threadName(title: string | undefined, agentName: string | undefined) {
  const name = title?.trim();
  return name && name !== agentName?.trim() ? name : undefined;
}

export function AgentStudioBar({
  agent,
  conversation,
  disabled = false,
}: {
  agent?: AgentProfile;
  conversation?: { id: string; title?: string };
  disabled?: boolean;
}) {
  const profileOpen = useContextPanel((state) => state.tab === "profile");
  const railShown = useRailShown((state) => state.value);
  const conversationActions = useConversationActions({
    conversation: conversation ?? { id: "" },
    disabled,
  });
  const [sharing, setSharing] = useState(false);
  const shareable = Boolean(conversation?.id && agent?.project_id);
  const rows = conversation ? (
    <>
      {shareable ? (
        <>
          <MenuItem icon={Share2} label="Share in project" onSelect={() => setSharing(true)} />
          <MenuSeparator />
        </>
      ) : null}
      {conversationActions.rows}
    </>
  ) : undefined;
  return (
    <>
      <ChannelHeader
        leading={<AgentAvatar agent={agent} face size="xs" />}
        name={agent?.name ?? "Agent"}
        thread={threadName(conversation?.title, agent?.name)}
        actions={[
          {
            id: "tools",
            icon: Wrench,
            label: "Tools",
            priority: 3,
            pressed: railShown,
            onSelect: () => useRailShown.getState().set(!railShown),
          },
          {
            id: "profile",
            icon: profileIcons.agent,
            label: "Profile",
            priority: 5,
            pressed: profileOpen,
            onSelect: () => useContextPanel.getState().toggle("profile"),
          },
          ...chatMoreItem(rows),
        ]}
      />
      {conversation ? conversationActions.dialogs : null}
      {conversation && shareable ? (
        <ShareChatDialog
          open={sharing}
          conversationId={conversation.id}
          agentName={agent?.name ?? ""}
          onClose={() => setSharing(false)}
        />
      ) : null}
    </>
  );
}

const headingAvatarClass = "[&_.agent-avatar]:size-8! [&_.agent-avatar]:text-control!";

export function AgentConversationHeading({
  conversation,
  agent,
  disabled,
  actions,
  panelPicker,
}: {
  conversation?: { id: string; title?: string };
  agent?: AgentProfile;
  disabled: boolean;
  actions?: ReactNode;
  panelPicker?: ReactNode;
}) {
  return (
    <FramedBar
      className={cn("agent-conversation-heading", windowToolbarClass)}
      data-window-toolbar=""
      data-tauri-drag-region=""
      data-misty-window-titlebar-region="true"
      start={
        <>
          {panelPicker ? (
            <span className={cn("inline-flex flex-none", headingAvatarClass)}>
              <AgentAvatar agent={agent} />
            </span>
          ) : (
            <AgentIdentity
              agent={agent}
              className={cn(
                "inline-flex min-w-0 max-w-[60%] flex-[0_1_auto] items-center gap-1.5",
                headingAvatarClass,
              )}
            />
          )}
          {panelPicker}
        </>
      }
    >
      {conversation || actions ? (
        <div className="flex flex-none items-center justify-end [&>*]:shrink-0">
          {conversation && (
            <AgentConversationActions conversation={conversation} disabled={disabled} />
          )}
          {actions}
        </div>
      ) : null}
    </FramedBar>
  );
}
