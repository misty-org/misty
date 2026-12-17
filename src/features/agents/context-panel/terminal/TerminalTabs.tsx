import type { ReactNode, RefObject } from "react";
import { ArrowLeft, ArrowRight, Pencil, Plus, Terminal, X } from "lucide-react";
import { MenuItem, MenuSeparator, StateMark, TabStrip } from "@misty/ui";
import { useShortcutLabel } from "@/features/shortcuts";
import { useLocalTabCommands } from "./local_tab_commands";
import { reorderModeTab } from "./mode_sessions";
import { terminalSessionName, type useModeTerminalTabs } from "./mode_tabs";

interface Props {
  host: RefObject<HTMLElement | null> | null;
  chat: string;
  tabs: ReturnType<typeof useModeTerminalTabs>["tabs"];
  active: string;
  opening: boolean;
  after: ReactNode;
  end: ReactNode;
  onSelect(id: string): void;
  onRename(id: string): void;
  onDuplicate(folder: string): void;
  onClose(id: string): void;
}

// Route every command to the tab that opened the menu. A secondary click
// on a background tab must not switch the foreground terminal or its PTY.
export function TerminalTabs({
  host,
  chat,
  tabs,
  onRename,
  onDuplicate,
  opening,
  ...strip
}: Props) {
  useLocalTabCommands(opening ? null : host, chat, strip.active, onRename, strip.onSelect);
  const shortcut = useShortcutLabel("workspace.rename_tab");
  const move = (id: string, index: number) => reorderModeTab(chat, id, index);
  return (
    <TabStrip
      {...strip}
      label="Local terminals"
      onReorder={move}
      tabs={tabs.map(({ id, folder, title, state }, index) => ({
        id,
        label: title,
        full: terminalSessionName(folder, title),
        icon:
          state === "blocked" ? (
            <StateMark kind="waiting" />
          ) : state === "working" ? (
            <StateMark kind="working" />
          ) : (
            <Terminal />
          ),
        closeLabel: `Close ${title}`,
        menu: (
          <>
            <MenuItem
              icon={Plus}
              label={folder ? "New tab in this folder" : "New tab in private folder"}
              disabled={opening}
              onSelect={() => onDuplicate(folder)}
            />
            <MenuItem
              icon={Pencil}
              label="Rename tab"
              shortcut={shortcut}
              onSelect={() => onRename(id)}
            />
            <MenuSeparator />
            <MenuItem
              icon={ArrowLeft}
              label="Move tab left"
              shortcut="Alt+Shift+←"
              disabled={index === 0}
              onSelect={() => move(id, index - 1)}
            />
            <MenuItem
              icon={ArrowRight}
              label="Move tab right"
              shortcut="Alt+Shift+→"
              disabled={index === tabs.length - 1}
              onSelect={() => move(id, index + 1)}
            />
            <MenuSeparator />
            <MenuItem icon={X} label="Close tab" danger onSelect={() => strip.onClose(id)} />
          </>
        ),
      }))}
    />
  );
}
