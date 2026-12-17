import { agentAccountId } from "@/features/agents/personal/agent_account";
import { currentSpaceKey } from "@/features/agents/engines/engines_api";
import { invoke } from "@/native/invoke";
import { pickPaths } from "@/shared/lib/file_pick";
import { errorText } from "@/features/agents/context-panel/project_api";
import { initialHerdrGrid, pixelArgs } from "./herdr_launch_grid";
import { terminalAPI } from "./terminal_api";
import type { TerminalPane } from "./terminal_store";

// Only a person's explicit action can launch a shell. The view itself only attaches.
export async function chooseTerminalFolder(
  scope: string,
  mounted: () => boolean,
  prefix: "tui-" | "mode-terminal-",
  existing: readonly TerminalPane[] = [],
  stage: HTMLElement | null = null,
) {
  const account = agentAccountId();
  const space = currentSpaceKey() || "personal";
  const current = () =>
    mounted() && agentAccountId() === account && (currentSpaceKey() || "personal") === space;
  const [path] = await pickPaths({
    folders: true,
    title: prefix === "tui-" ? "Choose a Herdr folder" : "Choose a terminal folder",
  });
  if (!path || !current()) return;
  const live = existing.find((entry) => entry.folder === path);
  if (live) return live;
  const grid = prefix === "tui-" ? await initialHerdrGrid(stage) : { cols: 100, rows: 30 };
  if (!current()) return;
  const id = prefix + crypto.randomUUID();
  let folder = path;
  try {
    await terminalAPI.open(id, path, grid.cols, grid.rows, false, false, scope, ...pixelArgs(grid));
  } catch (reason) {
    if (!current()) return;
    // Existing projects need no additional grant. Only the native dialog can link a new one.
    if (errorText(reason) !== "That path isn't in a linked folder.") throw reason;
    const proposed = await invoke<string>("space_folder_grant_scope", { path });
    if (!current()) return;
    // The chat grant also accepts file paths and can interpret a dotted folder as a file.
    if (proposed !== path) {
      throw new Error(
        "Choose a linked folder. Linking this selection would grant access to a different folder.",
      );
    }
    const granted = await invoke<string | null>("space_folder_grant", { account, space, path });
    if (!granted || !current()) return;
    if (granted !== path)
      throw new Error("The linked folder changed. Choose the exact folder again.");
    folder = granted;
    // The native grant prompt can stay open across a window resize or a
    // display change. Herdr reads the terminal geometry on its first frame.
    const approvedGrid = prefix === "tui-" ? await initialHerdrGrid(stage) : grid;
    if (!current()) return;
    await terminalAPI.open(
      id,
      folder,
      approvedGrid.cols,
      approvedGrid.rows,
      false,
      false,
      scope,
      ...pixelArgs(approvedGrid),
    );
  }
  return { id, folder };
}
