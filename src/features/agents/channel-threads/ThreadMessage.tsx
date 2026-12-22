import {
  Avatar,
  AvatarFallback,
  Badge,
  ChannelMessage,
  ChannelMessageText,
  GuestCommentFiles,
  isOutgoingConversationMessage,
} from "@misty/ui";
import { Bot, UserRound } from "lucide-react";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import {
  spaceChatParts,
  useMemberPicture,
} from "@/features/agents/spaces-gateway/space_chat_parts";
import { messageStamp } from "@/features/agents/conversations/view/AgentChatFaces";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { decodeBody } from "./thread_body";
import { guestCommentFiles } from "./guest_comment_files";
import type { ThreadPeople } from "./thread_conversation";
import type { OpenedMessage } from "./thread_types";

function PersonFace({
  userId,
  name,
  version,
  size = "lg",
}: {
  userId: string;
  name: string;
  version?: number;
  size?: "xs" | "sm" | "default" | "lg";
}) {
  const picture = useMemberPicture(userId, version);
  const { ChatAvatar } = spaceChatParts.get();
  return <ChatAvatar id={userId} name={name} size={size} src={picture ?? undefined} />;
}

// Guest rows carry the link creator's sender ID, and MCP rows carry the
// approver's. Neither is the commenter. Never show their name or photo.
export function commentIdentity(
  message: OpenedMessage,
  people: ThreadPeople,
  size: "xs" | "lg" = "lg",
) {
  if (message.row.kind !== "comment") return;
  const body = decodeBody<Record<string, unknown>>(message.row.body);
  const connected = typeof body?.via_mcp_client === "string" && !!body.via_mcp_client.trim();
  const guest = body && ("guest_name" in body || "guest_link_id" in body);
  const alias =
    typeof body?.guest_name === "string"
      ? body.guest_name
          .replace(/[\p{Cc}\p{Cf}]/gu, "")
          .replace(/\s+/g, " ")
          .trim()
          .slice(0, 80)
      : "";
  const id = message.row.sender_user_id;
  const person = body && !guest && !("via_mcp_client" in body);
  const name = connected
    ? "Connected agent"
    : guest
      ? alias && alias !== "Guest"
        ? `Guest (${alias})`
        : "Guest"
      : person
        ? people.nameOf(id)
        : "Unknown commenter";
  const Icon = connected ? Bot : UserRound;
  return {
    name,
    avatar: (
      <Avatar size={size} tone={person ? personTone(id || name) : undefined} aria-hidden>
        <AvatarFallback>{person ? personInitials(name) : <Icon />}</AvatarFallback>
      </Avatar>
    ),
  };
}

export function threadIdentity(
  message: OpenedMessage,
  people: ThreadPeople,
  agent: AgentProfile | undefined,
  size: "xs" | "lg",
) {
  const comment = commentIdentity(message, people, size);
  if (comment) return comment;
  if (message.row.kind === "person") {
    const id = message.row.sender_user_id;
    const name = people.nameOf(id);
    return {
      name,
      avatar: <PersonFace userId={id} name={name} version={people.versionOf(id)} size={size} />,
    };
  }
  return agent
    ? { name: agent.name, avatar: <AgentAvatar agent={agent} face size={size} /> }
    : undefined;
}

function threadMessageOutgoing(message: OpenedMessage, viewerUserId?: string | null): boolean {
  if (message.row.kind === "person") {
    return isOutgoingConversationMessage(
      { role: "human", userId: message.row.sender_user_id },
      viewerUserId,
    );
  }
  if (message.row.kind === "comment") {
    const body = decodeBody<Record<string, unknown>>(message.row.body);
    const isGuest = Boolean(body && ("guest_name" in body || "guest_link_id" in body));
    const isMcp = Boolean(body && "via_mcp_client" in body);
    if (isGuest || isMcp) {
      return isOutgoingConversationMessage(
        { role: isMcp ? "agent" : "human", userId: null },
        viewerUserId,
      );
    }
    return isOutgoingConversationMessage(
      { role: "human", userId: message.row.sender_user_id },
      viewerUserId,
    );
  }
  return isOutgoingConversationMessage(
    { role: "agent", userId: message.row.sender_user_id },
    viewerUserId,
  );
}

export function ThreadMessage({
  message,
  agent,
  people,
  tools,
  onOpen,
  children,
}: {
  message: OpenedMessage;
  agent?: AgentProfile;
  people: ThreadPeople;
  tools?: React.ReactNode;
  onOpen?(): void;
  children?: React.ReactNode;
}) {
  const author = threadIdentity(message, people, agent, "lg");
  if (!author) return null;
  const stamp = messageStamp(message.row.created_at);
  const comment = message.row.kind === "comment";
  const files = comment && guestCommentFiles(message);
  const outgoing = threadMessageOutgoing(message, people.me);
  return (
    <ChannelMessage
      {...author}
      outgoing={outgoing}
      data-message-id={message.nonce}
      {...(comment
        ? {
            "aria-label": `Comment from ${author.name}`,
            badge: <Badge>Comment</Badge>,
          }
        : onOpen
          ? {
              role: "button",
              tabIndex: 0,
              className: "cursor-pointer",
              onClick: onOpen,
              onKeyDown: (event: React.KeyboardEvent) => {
                if (event.key === "Enter") onOpen();
              },
            }
          : {})}
      time={stamp.time}
      timeFull={stamp.full}
      dateTime={message.row.created_at}
      tools={comment ? undefined : tools}
    >
      <ChannelMessageText failed={comment && message.failed}>
        {comment
          ? message.failed
            ? "This comment couldn't be opened on this device."
            : message.text
          : children}
      </ChannelMessageText>
      {files && <GuestCommentFiles files={files} />}
    </ChannelMessage>
  );
}
