import { Bot, Hash, Terminal } from "lucide-react";
import { Emoji, RoleDot, SuggestionItem, SuggestionPopup, Text } from "@misty-ui/desktop";
import type { ChatComposerSuggestion } from "@/features/spaces/api/dto/spaceChat";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";

const groupTitles: Record<ChatComposerSuggestion["kind"], string> = {
  member: "Members",
  role: "Roles",
  agent: "Bots",
  channel: "Channels",
  emoji: "Emoji",
  command: "Commands",
};

export function ComposerSuggestionsPopup(props: {
  suggestions: readonly ChatComposerSuggestion[];
  activeIndex: number;
  onHoverIndex(index: number): void;
  onSelect(suggestion: ChatComposerSuggestion): void;
}) {
  let lastKind = "";
  return (
    <SuggestionPopup
      aria-label="Suggestions"
      followSelection
      sideOffset={18}
      anchorClassName="-inset-x-3"
    >
      {props.suggestions.map((suggestion, index) => {
        const heading = suggestion.kind !== lastKind ? groupTitles[suggestion.kind] : "";
        lastKind = suggestion.kind;
        return (
          <div key={`${suggestion.kind}:${suggestion.id}`} role="presentation">
            {heading ? (
              <Text as="div" size="caption" weight="medium" tone="muted" className="px-2 pt-2 pb-1">
                {heading}
              </Text>
            ) : null}
            <SuggestionItem
              selected={index === props.activeIndex}
              onPointerEnter={() => props.onHoverIndex(index)}
              onPointerDown={() => props.onSelect(suggestion)}
              icon={
                suggestion.kind === "command" ? (
                  suggestion.botName ? (
                    <Bot aria-hidden="true" />
                  ) : (
                    <Terminal aria-hidden="true" />
                  )
                ) : suggestion.kind === "channel" ? (
                  <Hash aria-hidden="true" />
                ) : suggestion.kind === "emoji" ? (
                  suggestion.imageUrl ? (
                    <img
                      src={suggestion.imageUrl}
                      alt=""
                      className="size-4 object-contain"
                      draggable={false}
                    />
                  ) : (
                    <Emoji emoji={suggestion.emoji} />
                  )
                ) : suggestion.kind !== "role" ? (
                  <ChatAvatar id={suggestion.id} name={suggestion.label} size="xs" />
                ) : (
                  <RoleDot color={suggestion.color} />
                )
              }
              label={
                suggestion.kind === "command"
                  ? `/${suggestion.label}`
                  : suggestion.kind === "role"
                    ? `@${suggestion.label}`
                    : suggestion.kind === "channel"
                      ? `#${suggestion.label}`
                      : suggestion.label
              }
              detail={suggestion.detail}
            />
          </div>
        );
      })}
    </SuggestionPopup>
  );
}
