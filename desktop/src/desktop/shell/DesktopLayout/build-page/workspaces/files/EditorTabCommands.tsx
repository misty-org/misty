import type { RefObject } from "react";
import type { EditorOwner } from "./workspaceDrafts";
import { useEditorCommand } from "./useEditorCommand";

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
