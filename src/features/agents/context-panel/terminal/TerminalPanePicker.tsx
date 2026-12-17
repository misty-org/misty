import type { RefObject } from "react";
import { isMacPlatform } from "./links";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Text,
} from "@misty/ui";
import { folderName } from "@/features/agents/engines/engines_api";
import { editLayout, layoutFor, scratchTerminalLabel } from "./mode_sessions";
import { terminalPanes, useTerminalStore } from "./terminal_store";
import { useTerminalLive } from "./terminal_live";
import { focusPane, paneIds } from "./tile_layout";

export type TerminalPickerView = "switch" | "help";

// Herdr's prefix help and workspace navigation, scoped to the Shells
// client's tabs and panes. The native Herdr TUI handles its own prefix.
const shortcuts = [
  ["W or G", "Switch terminal"],
  ["C", "New tab in the same folder"],
  ["P or N", "Previous or next tab"],
  ["1–9", "Switch to a numbered tab"],
  ["V or –", "Split right or down"],
  ["Tab or Shift+Tab", "Next or previous pane"],
  ["H J K L", "Focus a pane in that direction"],
  ["Shift+H J K L", "Swap panes"],
  ["Z", "Zoom or restore the focused pane"],
  ["R", "Resize with arrows, then Escape"],
  ["=", "Equalize pane sizes"],
  ["Shift+T or Shift+P", "Rename the tab or pane"],
  ["[", "Enter copy mode"],
  ["X or Shift+X", "Close the pane or tab"],
  ["Q", "Detach without stopping shells"],
  ["Ctrl+B", "Send Ctrl+B to the shell"],
] as const;

interface Props {
  view: TerminalPickerView;
  chat: string;
  focused: string;
  root: RefObject<HTMLDivElement | null>;
  onClose(): void;
  onSelect(id: string): void;
}

function PaneSearch({ chat, focused, onSelect, onClose }: Props) {
  const tabs = useTerminalStore((state) => state.tabsByChat[chat]);
  const live = useTerminalLive((state) => state.byId);
  const choose = (tabId: string, id: string) => {
    // A shell can disappear while filtering. Never reopen it or change Space.
    const current = useTerminalStore.getState().tabsByChat[chat]?.find((tab) => tab.id === tabId);
    if (
      !current ||
      !terminalPanes(current).some((p) => p.id === id) ||
      !paneIds(layoutFor(current).root).includes(id)
    )
      return;
    editLayout(chat, tabId, (layout) => focusPane(layout, id));
    onSelect(tabId);
    onClose();
  };
  return (
    <Command
      label="Switch terminal"
      loop
      filter={(_value, query, keywords = []) => {
        const text = keywords.join(" ").toLowerCase();
        return query
          .trim()
          .toLowerCase()
          .split(/\s+/)
          .every((word) => text.includes(word))
          ? 1
          : 0;
      }}
    >
      <CommandInput autoFocus placeholder="Find a tab, pane, folder or agent" />
      <CommandList>
        <CommandEmpty>No matching terminals in this workspace</CommandEmpty>
        {tabs?.flatMap((tab, index) => {
          const panes = terminalPanes(tab);
          const title = "Tab " + (index + 1) + (tab.title ? ", " + tab.title : "");
          return paneIds(layoutFor(tab).root).map((id, position) => {
            const pane = panes.find((p) => p.id === id);
            if (!pane) return null;
            const info = live[id];
            const label =
              info?.customLabel ||
              info?.title ||
              (pane.folder ? folderName(pane.folder) : scratchTerminalLabel);
            const activity =
              info?.state === "blocked"
                ? "Waiting for input"
                : info?.state === "working"
                  ? "Working"
                  : "";
            const description = [
              title,
              panes.length > 1 ? "Pane " + (position + 1) : "",
              info?.agent,
              activity,
              pane.folder || "Private folder",
            ]
              .filter(Boolean)
              .join(", ");
            return (
              <CommandItem
                key={id}
                value={id}
                keywords={[label, description]}
                label={label}
                checked={id === focused}
                description={description}
                onSelect={() => choose(tab.id, id)}
              />
            );
          });
        })}
      </CommandList>
    </Command>
  );
}

export function TerminalPanePicker(props: Props) {
  const help = props.view === "help";
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    >
      <DialogContent
        data-terminal-picker=""
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          const host = props.root.current;
          if (!host?.isConnected || host.closest('[hidden], [inert], [aria-hidden="true"]')) return;
          const current = host.ownerDocument.activeElement;
          if (current && current !== host.ownerDocument.body && !host.contains(current)) return;
          const active = host.querySelector<HTMLElement>("[data-terminal-pane][data-focused]");
          active
            ?.querySelector<HTMLElement>(
              '[data-slot="terminal-chat"] button, [data-terminal-copy] textarea, .xterm-helper-textarea',
            )
            ?.focus();
        }}
      >
        <DialogHeader>
          <DialogTitle>{help ? "Terminal shortcuts" : "Switch terminal"}</DialogTitle>
        </DialogHeader>
        {help ? (
          <div className="flex flex-col gap-2">
            <Text size="meta" tone="muted" wrap>
              Press Ctrl+B in Shells, then one of these keys.
            </Text>
            {shortcuts.map(([key, label]) => (
              <div key={key} className="flex items-center justify-between gap-2">
                <Text size="control" wrap>
                  {label}
                </Text>
                <Text size="meta" tone="muted" className="shrink-0">
                  {key}
                </Text>
              </div>
            ))}
            <Text size="meta" tone="muted" wrap>
              {isMacPlatform()
                ? "Cmd+G moves to the next match. Cmd+Shift+[ or ] cycles all terminals."
                : "Ctrl+G moves to the next match. Ctrl+Alt+[ or ] cycles all terminals."}
            </Text>
            <Text size="meta" tone="muted" wrap>
              Choose Shells shortcuts in Settings → Shortcuts → Terminal. To switch input languages,
              assign the same shortcut you use in your system settings.
            </Text>
          </div>
        ) : (
          <PaneSearch {...props} />
        )}
      </DialogContent>
    </Dialog>
  );
}
