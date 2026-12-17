import { useState } from "react";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  MenuTrigger,
  Popover,
  PopoverContent,
} from "@misty/ui";
import { conversationName } from "./sidebar/conversation_groups";

export function ChatPanelPicker(props: {
  conversations: SpaceConversation[];
  currentUserId?: string;
  generalName?: string;
  selected: string;
  onSelect(conversationId: string): void;
}) {
  const [open, setOpen] = useState(false);
  const general = props.generalName || "general";
  const current = props.conversations.find((item) => item.id === props.selected);
  const title = current ? conversationName(current, props.currentUserId) : general;
  const rows = [
    { id: "", name: general },
    ...props.conversations
      .filter((item) => item.kind === "text")
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
      .map((item) => ({
        id: item.id,
        name: conversationName(item, props.currentUserId),
      })),
  ];
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <MenuTrigger
        shrink
        kind="popover"
        label="Chats"
        value={title}
        className="max-w-64 font-medium"
      />
      <PopoverContent align="start" kind="flush" aria-label="Chats">
        <Command label="Chats">
          <CommandInput aria-label="Search chats" placeholder="Search chats" />
          <CommandList>
            <CommandEmpty>No chats match.</CommandEmpty>
            <CommandGroup>
              {rows.map((row) => (
                <CommandItem
                  key={row.id || "everyone"}
                  value={`${row.id}:${row.name}`}
                  label={row.name}
                  checked={row.id === props.selected}
                  onSelect={() => {
                    setOpen(false);
                    props.onSelect(row.id);
                  }}
                />
              ))}
            </CommandGroup>
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
