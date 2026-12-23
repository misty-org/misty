import { detectFileTrigger, withFileReference } from "@misty/work/composer/file_references";
import { applySlashSelection, buildSlashMenuItems, detectSlashTrigger } from "@misty/work/composer/slash_commands";
import { askApp, type WorkspaceFile } from "@misty/work/host/app_requests";
import { FileKindMark, Icon, type Suggestion } from "@misty/ui-native";
import { Folder, Sparkles, SquareSlash } from "lucide-react-native";
import { useEffect, useState } from "react";
import { kindOf } from "@/library/kinds";
import { useAgents, useCommands } from "@/model/agent_store";
import type { Computer } from "@/model/types";

/** How many are drawn. Typing one more letter finds the rest. */
const mostShown = 40;
const typingPause = 150;

/** What could finish the command, skill or file being typed at the caret. */
export function useSuggestions(input: { computer?: Computer; engine: string; workspaceId: string; text: string; caret: number; write: (text: string) => void }) {
  const { computer, engine, workspaceId, text, caret, write } = input;
  const computerId = computer?.id ?? "";
  const slash = detectSlashTrigger(text, caret);
  const file = slash ? null : detectFileTrigger(text, caret);
  const commands = useCommands(computerId, engine, workspaceId);
  const [found, setFound] = useState<{ query: string; files: WorkspaceFile[]; problem?: string }>();
  const asksCommands = Boolean(slash && computer?.online);
  useEffect(() => {
    if (asksCommands) void useAgents.getState().loadCommands(computerId, engine, workspaceId);
  }, [asksCommands, computerId, engine, workspaceId]);

  const query = file && computer?.online ? file.query : undefined;
  useEffect(() => {
    if (query === undefined) return;
    let current = true;
    const timer = setTimeout(() => {
      askApp(computerId, "workspace.files.find", { workspace: workspaceId, query }).then(
        ({ files }) => current && setFound({ query, files }),
        (reason: Error) => current && setFound({ query, files: [], problem: reason.message }),
      );
    }, typingPause);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [computerId, query, workspaceId]);

  const none = { items: [] as Suggestion[], onPick: () => {} };
  const away = `${computer?.name ?? "The computer"} is asleep or offline, so`;
  if (slash) {
    const items = buildSlashMenuItems({ trigger: slash, provider: engine, catalog: commands?.value ?? { commands: [], skills: [] } }).slice(0, mostShown);
    if (!items.length && commands?.value) return none;
    return {
      items: items.map(({ id, type, label, description }) => ({
        id,
        label,
        line: description,
        mark: <Icon icon={type === "skill" ? Sparkles : SquareSlash} color="cream-muted" />,
      })),
      loading: !commands?.value && commands?.loading ? "Looking for commands" : undefined,
      note: !computer?.online ? `${away} its commands can’t be read.` : commands?.problem,
      onPick: (id: string) => {
        const item = items.find((each) => each.id === id);
        if (item && item.type !== "slash-command") write(applySlashSelection(text, slash, item).text);
      },
    };
  }
  if (file) {
    if (!computer?.online) return { ...none, note: `${away} its files can’t be listed.` };
    const files = (found?.files ?? []).slice(0, mostShown);
    const waiting = found?.query !== file.query;
    return {
      items: files.map(({ path, isDir }) => {
        const name = path.split("/").at(-1) ?? path;
        return {
          id: path,
          label: name,
          line: path === name ? undefined : path,
          mark: isDir ? <Icon icon={Folder} size="detail" color="cream-muted" /> : <FileKindMark bare kind={kindOf(name)} />,
        };
      }),
      loading: waiting ? "Looking for files" : undefined,
      note: found?.problem ?? "No files match",
      onPick: (path: string) => write(withFileReference(text, file, path)),
    };
  }
  return none;
}
