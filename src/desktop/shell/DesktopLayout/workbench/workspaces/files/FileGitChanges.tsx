// Adapted from Orca terminal-workspace-editor-shortcuts.ts. MIT © 2026 Lovecast Inc.
import { useEffect, useRef, useState } from "react";
import { WorkspaceGitChanges } from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { useShortcutLabel } from "@/features/shortcuts";
import type { EditorOwner } from "./workspace_drafts";
import { useEditorCommand } from "./use_editor_command";
import { validRelative } from "./workspace_files";

const command = "editor.toggleChangesView";
type Comparison = { pending: true } | { error: true } | { patch: string };
export function FileGitChanges({
  owner,
  path,
  dirty,
}: {
  owner: EditorOwner;
  path: string;
  dirty: boolean;
}) {
  const [status, setStatus] = useState<Comparison>();
  const anchor = useRef<HTMLButtonElement>(null);
  const shortcut = useShortcutLabel(command);
  const toggle = () => {
    setStatus((old) => (old ? undefined : { pending: true }));
  };
  const { eligible, current, key } = useEditorCommand(
    command,
    owner,
    anchor,
    toggle,
    validRelative(path),
    !!status,
  );
  useEffect(() => {
    if (!eligible) {
      setStatus(undefined);
      return;
    }
    if (!status || !("pending" in status)) return;
    let live = true;
    void repositoryForgeAPI
      .workingDiff(owner.root, "all")
      .then((result) => {
        if (!live || !current()) return;
        const files = result.files.filter((file) => file.path === path);
        setStatus(files.length > 1 ? { error: true } : { patch: files[0]?.patch ?? "" });
      })
      .catch(() => {
        if (live && current()) setStatus({ error: true });
      });
    return () => {
      live = false;
    };
  }, [eligible, owner, path, status, current]);
  return !eligible ? null : (
    <WorkspaceGitChanges
      anchorRef={anchor}
      path={path}
      dirty={dirty}
      shortcut={shortcut}
      status={status}
      onToggle={toggle}
      onClose={() => setStatus(undefined)}
      onKey={key}
    />
  );
}
