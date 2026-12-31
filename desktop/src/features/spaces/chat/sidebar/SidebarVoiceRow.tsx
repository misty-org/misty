import type React from "react";
import {
  Avatar,
  AvatarFallback,
  NavRow,
  NavRowLabel,
  spaceIcons,
  Text,
  VoiceFaces,
} from "@misty-ui/desktop";
import { voicePath } from "@/shared/lib/voicePath";
import { personInitials } from "@/shared/lib/personInitials";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { noticesMuted, type MessageNoticePrefs } from "@/shared/lib/messageNotices";
import { ChannelRowMenu, spaceChatPath } from "@/features/spaces";
import type { SpaceConversation, SpaceMember } from "@/features/spaces/api/dto/entities";
import { sidebarMarkSlotClass } from "./styles";

const VoiceIcon = spaceIcons.voice;

export function SidebarVoiceRow(props: {
  spaceId: string;
  path: string;
  conversation: SpaceConversation;
  notices: MessageNoticePrefs;
  activeVoice?: { spaceId: string; channelId: string } | null;
  inVoice?: Record<string, string[]>;
  speaking: readonly string[];
  members?: SpaceMember[];
  open: (path: string, event?: React.MouseEvent) => void;
}) {
  const { spaceId, path, conversation, notices, activeVoice, inVoice, speaking, members, open } =
    props;
  const here = path === voicePath(spaceId, conversation.id);
  const connected = activeVoice?.spaceId === spaceId && activeVoice.channelId === conversation.id;
  const people = inVoice?.[conversation.id] ?? [];
  return (
    <div>
      <ChannelRowMenu
        spaceId={spaceId}
        conversation={conversation}
        onDeleted={() => (here ? open(spaceChatPath(spaceId)) : undefined)}
      >
        <NavRow
          current={here}
          muted={noticesMuted(notices, spaceId, conversation.id)}
          className="gap-(--ui-row-gap)"
          onClick={(event) => open(voicePath(spaceId, conversation.id), event)}
        >
          <span className={sidebarMarkSlotClass}>
            <VoiceIcon aria-hidden="true" />
          </span>
          <NavRowLabel bright={here || connected} className="flex-1">
            {conversation.title}
          </NavRowLabel>
          {conversation.user_limit && conversation.user_limit > 0 ? (
            <Text size="caption" tone="muted" className="tabular-nums">
              {`${people.length}/${conversation.user_limit}`}
            </Text>
          ) : null}
          <VoiceFaces
            people={people.map((userId) => {
              const member = members?.find((candidate) => candidate.user_id === userId);
              const name = member?.name ?? "Someone";
              return {
                name,
                speaking: connected && speaking.includes(userId),
                avatar: (
                  <Avatar size="xs" outline={avatarOutline(member?.avatar_decoration)}>
                    <AvatarFallback>{personInitials(name)}</AvatarFallback>
                  </Avatar>
                ),
              };
            })}
          />
        </NavRow>
      </ChannelRowMenu>
      {conversation.voice_status ? (
        <Text as="p" size="caption" tone="muted" className="m-0 pl-7 pr-2 pb-1">
          {conversation.voice_status}
        </Text>
      ) : null}
    </div>
  );
}
