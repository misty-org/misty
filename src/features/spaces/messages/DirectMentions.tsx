import { useMemo, type KeyboardEvent, type RefObject } from "react";
import { SuggestionItem, SuggestionList } from "@misty/ui";
import { AgentMark } from "@/features/agents";
import { useChatSuggestions } from "@/features/spaces/chat/hooks/use_chat_suggestions";
import { useMentionableAgents } from "@/features/spaces/chat/own_agents";

export function useDirectMentions({
  me,
  dmId,
  name,
  draft,
  setDraft,
  inputRef,
}: {
  me: string;
  dmId: string;
  name: string;
  draft: string;
  setDraft(next: string): void;
  inputRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const agents = useMentionableAgents(me);
  const suggestions = useChatSuggestions({
    spaceId: "",
    members: [],
    agents,
    currentUserId: me,
  });
  const listed = suggestions.open && suggestions.suggestions.length > 0;
  const team = useMemo(
    () =>
      me && agents.length > 0
        ? {
            spaceId: "direct",
            conversationId: dmId,
            sender: me,
            channelName: `@${name}`,
            members: [],
            roles: [],
            agents,
          }
        : undefined,
    [agents, dmId, me, name],
  );
  const selectMention = (label: string) => {
    setDraft(draft.replace(/(^|\s)@[^\s@]*$/, `$1@${label} `));
    suggestions.close();
    requestAnimationFrame(() => {
      const area = inputRef.current;
      if (!area) return;
      area.focus();
      area.setSelectionRange(area.value.length, area.value.length);
    });
  };
  const onChange = (value: string) => {
    setDraft(value);
    const match = value.match(/(?:^|\s)@([^\s@]*)$/);
    if (match) suggestions.openAt(match[1]);
    else suggestions.close();
  };
  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (!listed) return false;
    const count = suggestions.suggestions.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      suggestions.setActiveIndex((current) => (current + step + count) % count);
      return true;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      suggestions.setOpen(false);
      return true;
    }
    if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey) {
      e.preventDefault();
      const picked = suggestions.suggestions[suggestions.activeIndex];
      if (picked) selectMention(picked.label);
      return true;
    }
    return false;
  };
  const overlay = listed ? (
    <SuggestionList aria-label="Work agents and bots">
      {suggestions.suggestions.map((suggestion, index) => (
        <SuggestionItem
          key={`${suggestion.kind}:${suggestion.id}`}
          selected={index === suggestions.activeIndex}
          onPointerEnter={() => suggestions.setActiveIndex(index)}
          onPointerDown={() => selectMention(suggestion.label)}
          icon={<AgentMark agentId={suggestion.id} />}
          label={suggestion.label}
          detail={suggestion.detail}
        />
      ))}
    </SuggestionList>
  ) : null;
  return { team, overlay, onChange, onKeyDown };
}
