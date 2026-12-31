import { useState, type ReactNode } from "react";
import { Plus } from "lucide-react";
import {
  BotIcon,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  IconButton,
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@misty-ui/desktop";
import { useBotsStore } from "@/features/sessions";
import { useShortcutLabel } from "@/features/shortcuts";
import {
  conversationPath,
  isPrivateAudience,
  spaceChatPath,
  useSpaceConversationList,
} from "@/features/spaces";
import { botsPath } from "@/desktop/shell/DesktopLayout/bots/botChats";
import { hubParts } from "@/desktop/shell/DesktopLayout/hub/hubParts";
import { hubRoute } from "@/shared/lib/hubRoute";

/** A searchable New Tab popover listing the page's places alongside recently closed tabs/groups. */
export function NewTabPopover({
  open,
  onOpenChange,
  placeholder,
  children,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  placeholder: string;
  children: ReactNode;
}) {
  const shortcut = useShortcutLabel("workspace.new_tab");
  const [query, setQuery] = useState("");
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        if (!next) setQuery("");
        onOpenChange(next);
      }}
    >
      <PopoverTrigger asChild>
        <IconButton label="New tab" shortcut={shortcut || undefined}>
          <Plus />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="start" side="bottom" kind="flush" size="md" data-misty-layer-portal>
        {open ? (
          <Command label="New tab">
            <CommandInput
              value={query}
              onValueChange={setQuery}
              placeholder={placeholder}
              aria-label={placeholder}
              autoFocus
            />
            <CommandList>
              <CommandEmpty>No matches</CommandEmpty>
              {children}
            </CommandList>
          </Command>
        ) : null}
      </PopoverContent>
    </Popover>
  );
}

export function BotRows({ onPick }: { onPick(route: string): void }) {
  const botsById = useBotsStore((state) => state.botsById);
  const bots = Object.values(botsById).filter((bot) => !bot.archived);
  return (
    <>
      {bots.length ? (
        <CommandGroup>
          {bots.map((bot) => (
            <CommandItem
              key={bot.botId}
              value={`bot:${bot.botId}`}
              icon={
                <BotIcon seed={bot.botId} variant={bot.avatar || undefined} className="size-4" />
              }
              label={bot.name}
              keywords={[bot.name]}
              onSelect={() => onPick(botsPath({ bot: bot.botId }))}
            />
          ))}
        </CommandGroup>
      ) : null}
      {bots.length ? <CommandSeparator /> : null}
      <CommandGroup>
        <CommandItem
          value="new-bot"
          icon={Plus}
          label="New Bot"
          onSelect={() => onPick(botsPath({ making: true }))}
        />
      </CommandGroup>
    </>
  );
}

export function HubRows({ onPick }: { onPick(route: string): void }) {
  return (
    <CommandGroup>
      {hubParts.map((part) => (
        <CommandItem
          key={part.value}
          value={`hub:${part.value}`}
          icon={part.icon}
          label={part.label}
          keywords={[part.label]}
          onSelect={() => onPick(hubRoute(part.value))}
        />
      ))}
    </CommandGroup>
  );
}

export function ChannelRows({ spaceId, onPick }: { spaceId: string; onPick(route: string): void }) {
  const conversations = useSpaceConversationList(spaceId).data ?? [];
  const channels = conversations.filter(
    (item) => item.kind !== "voice" && !isPrivateAudience(item) && item.readable !== false,
  );
  return (
    <CommandGroup>
      <CommandItem
        value="channel:general"
        label="general"
        onSelect={() => onPick(spaceChatPath(spaceId))}
      />
      {channels.map((item) => (
        <CommandItem
          key={item.id}
          value={`channel:${item.id}`}
          label={item.title}
          keywords={[item.title]}
          onSelect={() => onPick(conversationPath(spaceId, item))}
        />
      ))}
    </CommandGroup>
  );
}
