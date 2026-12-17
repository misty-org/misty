import { useState } from "react";
import { ListFilter } from "lucide-react";
import { Button, IconButton, SidebarSearchBar, Text } from "@misty/ui";

export function useConversationFilter() {
  const [query, setQuery] = useState("");
  const [unread, setUnread] = useState(false);
  const term = query.trim().replace(/^[#@]/, "").toLocaleLowerCase();
  const reset = () => {
    setQuery("");
    setUnread(false);
  };
  return {
    query,
    setQuery,
    unread,
    setUnread,
    reset,
    active: Boolean(term || unread),
    match: (count: number, ...names: string[]) =>
      (!unread || count > 0) &&
      (!term || names.some((name) => name.toLocaleLowerCase().includes(term))),
  };
}
type Filter = ReturnType<typeof useConversationFilter>;

export function ConversationFilter({
  filter,
  label,
  openFirst,
}: {
  filter: Filter;
  label: string;
  openFirst?: () => void;
}) {
  return (
    <SidebarSearchBar
      aria-label={label}
      placeholder="Search"
      value={filter.query}
      onChange={(event) => filter.setQuery(event.currentTarget.value)}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing || event.repeat || event.keyCode === 229) return;
        if (event.key === "Escape" && !filter.query && filter.unread) {
          event.preventDefault();
          event.stopPropagation();
          filter.reset();
        }
        if (event.key === "Enter" && filter.active && openFirst) {
          event.preventDefault();
          event.stopPropagation();
          openFirst();
        }
      }}
      actions={
        <IconButton
          label="Unread only"
          aria-pressed={filter.unread}
          onClick={() => filter.setUnread(!filter.unread)}
        >
          <ListFilter />
        </IconButton>
      }
    />
  );
}

export function NoConversations({ filter }: { filter: Filter }) {
  return (
    <div className="flex flex-col items-start gap-2 px-2 py-2">
      <Text tone="muted" size="meta" wrap>
        {filter.unread && !filter.query ? "All caught up" : "No matches"}
      </Text>
      <Button variant="quiet" onClick={filter.reset}>
        Clear filters
      </Button>
    </div>
  );
}
