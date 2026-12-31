import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import type {
  ChatComposerSuggestion,
  ChatSuggestionTrigger,
} from "@/features/spaces/api/dto/spaceChat";
import type { MentionableAgent } from "@misty/work/spaces/messageList";
import { isPrivateAudience } from "@misty/work/spaces/channelAudience";
import { useMemo, useState } from "react";
import { useSpaceConversationList } from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { conversationPath, spaceChatPath } from "@/features/spaces/chat/chatRoute";
import {
  searchEmoji,
  useEmojiData,
  useFrequentEmoji,
  useSkinTone,
  withSkinTone,
} from "@/features/spaces/chat/emoji/emojiData";
import {
  useSpaceCustomEmoji,
  useSpaceExpressionStore,
} from "@/features/spaces/chat/emoji/spaceExpressionStore";

const MAX_SUGGESTIONS = 24;

export function useChatSuggestions(options: {
  spaceId: string;
  members: SpaceMember[];
  agents?: readonly MentionableAgent[];
  roles?: readonly { id: string; name: string; color: string }[];
  currentUserId: string | undefined;
  canMentionEveryone?: boolean;
}) {
  const { spaceId, members, currentUserId } = options;
  const [open, setOpen] = useState(false);
  const [trigger, setTrigger] = useState<ChatSuggestionTrigger>("@");
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);

  const conversationData = useSpaceConversationList(open && trigger === "#" ? spaceId : "").data;
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const emojiData = useEmojiData(open && trigger === ":");
  const frequentEmoji = useFrequentEmoji((state) => state.value);
  const skinTone = useSkinTone((state) => state.value);
  const customEmoji = useSpaceCustomEmoji(spaceId);
  const imageUrls = useSpaceExpressionStore((state) => state.imageUrls);

  const suggestions = useMemo<ChatComposerSuggestion[]>(() => {
    const conversations = conversationData ?? [];
    const needle = query.trim().toLocaleLowerCase();
    if (trigger === "/") {
      const builtIns: ChatComposerSuggestion[] = [
        { kind: "command", id: "poll", label: "poll", detail: "Create a poll in this channel" },
        {
          kind: "command",
          id: "remind",
          label: "remind",
          detail: "Remind me about this chat (e.g. /remind 1h note)",
        },
        { kind: "command", id: "mute", label: "mute", detail: "Mute or unmute this channel" },
        {
          kind: "command",
          id: "call",
          label: "call",
          detail: "Start a voice call in this channel",
        },
        {
          kind: "command",
          id: "silent",
          label: "silent",
          detail: "Send a message without notifying anyone",
        },
        {
          kind: "command",
          id: "schedule",
          label: "schedule",
          detail: "Schedule a message for later",
        },
        { kind: "command", id: "time", label: "time", detail: "Insert a local timestamp" },
      ];
      const ownBots: ChatComposerSuggestion[] = (options.agents ?? [])
        .filter(
          (agent) =>
            Boolean(currentUserId) &&
            (!agent.owner_user_id || agent.owner_user_id === currentUserId),
        )
        .map((agent) => ({
          kind: "command" as const,
          id: `bot:${agent.agent_id}`,
          label: agent.agent_name.toLowerCase().replace(/\s+/g, "-"),
          detail: `Ask your Bot ${agent.agent_name}`,
          botName: agent.agent_name,
        }));
      const filtered = [...builtIns, ...ownBots].filter(
        (item) => !needle || `${item.label} ${item.detail}`.toLocaleLowerCase().includes(needle),
      );
      if (needle) {
        filtered.sort((a, b) => {
          const ap = a.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
          const bp = b.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
          return ap - bp || a.label.localeCompare(b.label);
        });
      }
      return filtered.slice(0, MAX_SUGGESTIONS);
    }

    if (trigger === "#") {
      const generalName = space?.general_channel_name || "general";
      const channelItems: ChatComposerSuggestion[] = [
        {
          kind: "channel",
          id: "general",
          label: generalName,
          detail: space?.general_channel_topic || "Main channel",
          url: spaceChatPath(spaceId),
        },
        ...conversations
          .filter(
            (conv) =>
              conv.readable !== false &&
              !isPrivateAudience(conv) &&
              conv.kind !== "voice" &&
              !conv.archived_at,
          )
          .map((conv) => ({
            kind: "channel" as const,
            id: conv.id,
            label: conv.title,
            detail: conv.topic || (conv.kind === "forum" ? "Forum" : "Channel"),
            url: conversationPath(spaceId, conv),
          })),
      ];
      const filtered = channelItems.filter(
        (item) => !needle || item.label.toLocaleLowerCase().includes(needle),
      );
      if (needle) {
        filtered.sort((a, b) => {
          const ap = a.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
          const bp = b.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
          return ap - bp || a.label.localeCompare(b.label);
        });
      }
      return filtered.slice(0, MAX_SUGGESTIONS);
    }

    if (trigger === ":") {
      if (needle.length < 2) return [];
      const customMatches: ChatComposerSuggestion[] = customEmoji
        .filter((item) => item.name.toLocaleLowerCase().includes(needle))
        .slice(0, 8)
        .map((item) => {
          useSpaceExpressionStore.getState().ensureEmojiUrl(spaceId, item.id);
          return {
            kind: "emoji" as const,
            id: `ce:${item.id}`,
            label: `:${item.name}:`,
            detail: item.animated ? "Space animated emoji" : "Space emoji",
            emoji: `ce:${item.id}`,
            imageUrl: imageUrls[`emoji:${spaceId}:${item.id}`],
            insertText: `:${item.name}:`,
          };
        });
      const standardMatches: ChatComposerSuggestion[] = emojiData
        ? searchEmoji(emojiData, needle, frequentEmoji)
            .slice(0, 16)
            .map((item) => {
              const glyph = withSkinTone(item, skinTone);
              const shortcode = item.names[0] ?? "";
              return {
                kind: "emoji" as const,
                id: `${shortcode}:${glyph}`,
                label: `:${shortcode}:`,
                detail: shortcode.replace(/_/g, " "),
                emoji: glyph,
              };
            })
        : [];
      return [...customMatches, ...standardMatches].slice(0, 16);
    }

    const people: ChatComposerSuggestion[] = members
      .filter((member) => member.user_id !== currentUserId)
      .map((member) => ({
        kind: "member",
        id: member.user_id,
        label: member.name,
        detail:
          member.username && member.username !== member.name ? `@${member.username}` : member.email,
      }));
    const agents: ChatComposerSuggestion[] = (options.agents ?? [])
      .filter(
        (agent) =>
          Boolean(currentUserId) && (!agent.owner_user_id || agent.owner_user_id === currentUserId),
      )
      .map((agent) => ({
        kind: "agent",
        id: agent.agent_id,
        label: agent.agent_name,
        detail: agent.detail || "Bot in Work",
      }));
    const roles: ChatComposerSuggestion[] = (options.roles ?? []).map((role) => ({
      kind: "role",
      id: role.id,
      label: role.name,
      detail: "Role",
      color: role.color,
    }));
    const broadcasts: ChatComposerSuggestion[] = options.canMentionEveryone
      ? [
          {
            kind: "role",
            id: "broadcast:everyone",
            label: "everyone",
            detail: "Notify everyone in this Space",
            color: "",
          },
          {
            kind: "role",
            id: "broadcast:channel",
            label: "channel",
            detail: "Notify everyone in this channel",
            color: "",
          },
          {
            kind: "role",
            id: "broadcast:here",
            label: "here",
            detail: "Notify everyone online here",
            color: "",
          },
        ]
      : [];
    const filtered = [...broadcasts, ...people, ...roles, ...agents].filter(
      (item) => !needle || `${item.label} ${item.detail}`.toLocaleLowerCase().includes(needle),
    );
    if (needle) {
      filtered.sort((a, b) => {
        const aPrefix = a.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
        const bPrefix = b.label.toLocaleLowerCase().startsWith(needle) ? 0 : 1;
        return aPrefix - bPrefix || a.label.localeCompare(b.label);
      });
    }
    return filtered.slice(0, MAX_SUGGESTIONS);
  }, [
    conversationData,
    currentUserId,
    customEmoji,
    emojiData,
    frequentEmoji,
    imageUrls,
    members,
    options.agents,
    options.canMentionEveryone,
    options.roles,
    query,
    skinTone,
    space?.general_channel_name,
    space?.general_channel_topic,
    spaceId,
    trigger,
  ]);

  return {
    suggestions,
    trigger,
    open,
    setOpen,
    query,
    setQuery,
    activeIndex,
    setActiveIndex,
    openAt: (nextQuery = "", nextTrigger: ChatSuggestionTrigger = "@") => {
      setTrigger(nextTrigger);
      setQuery(nextQuery);
      setActiveIndex(0);
      setOpen(true);
    },
    close: () => {
      setOpen(false);
      setQuery("");
    },
  };
}

export type ChatSuggestionsState = ReturnType<typeof useChatSuggestions>;
