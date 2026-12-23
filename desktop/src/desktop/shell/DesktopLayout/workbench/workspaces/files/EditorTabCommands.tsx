import type { RefObject } from "react";
import type { EditorOwner } from "./workspace_drafts";
import { useEditorCommand } from "./use_editor_command";

export function EditorTabCommands({
  owner,
  anchor,
  closeGroup,
}: {
  owner: EditorOwner;
  anchor: RefObject<HTMLDivElement | null>;
  closeGroup: () => void;
}) {
  useEditorCommand("tab.closeAll", owner, anchor, closeGroup, true);
  return null;
}
