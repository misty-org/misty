import {
  AgentFace,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  notify,
  type TabStripWorker,
} from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import { ENGINE_IDS, ENGINE_NAMES } from "@features/agents/engine-config/channels";
import { useSidePanel } from "@features/agents/context-panel/sidePanelStore";
import { terminalAPI, type KeptTerminal, type TerminalState } from "./terminalApi";
import { terminalsInTabs, useTerminalStore } from "./terminalStore";

const folderName = (folder: string) => folder.split(/[\\/]/).filter(Boolean).pop() ?? folder;

export function terminalWorkers(live: TerminalState | undefined): TabStripWorker[] | undefined {
  const engine = ENGINE_IDS.find((id) => id === live?.agent);
  if (!live || !engine || (live.state !== "working" && live.state !== "blocked")) return undefined;
  return [
    {
      id: engine,
      name: ENGINE_NAMES[engine],
      face: <AgentFace size="glyph" mark={`engine:${engine}`} />,
      doing: live.state === "blocked" ? "Waiting for you" : "Working",
    },
  ];
}

export function KeptTerminals({
  terminalChat,
  kept,
}: {
  terminalChat: string;
  kept: KeptTerminal[];
}) {
  const tabsByChat = useTerminalStore((state) => state.tabsByChat);
  const inTabs = terminalsInTabs(tabsByChat);
  const unseen = kept.filter((terminal) => !terminal.shown && !inTabs.has(terminal.id));
  if (!unseen.length) return null;
  return (
    <>
      <MenuSeparator />
      {unseen.map((terminal) => (
        <MenuSubmenu key={terminal.id} label={terminal.title || folderName(terminal.folder)}>
          <MenuItem
            label="Open in a tab"
            onSelect={() => {
              useTerminalStore.getState().reopenTab(terminalChat, terminal.id, terminal.folder);
              useSidePanel.getState().open("terminal");
            }}
          />
          <MenuItem
            label="Close terminal"
            onSelect={() =>
              void terminalAPI
                .close(terminal.id)
                .catch((cause: unknown) => notify({ message: errorText(cause), tone: "error" }))
            }
          />
        </MenuSubmenu>
      ))}
    </>
  );
}
