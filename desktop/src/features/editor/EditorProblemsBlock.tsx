import { useMemo } from "react";
import { EditorErrorList, Text, type EditorDiagnosticItem } from "@misty/ui";
import type { ProjectTarget } from "./project_access";
import {
  selectTargetDiagnostics,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import { lspLanguageDisplayName, projectTargetKey } from "@misty/work/project/editor_lsp_types";

/**
 * Dockable Problems block showing language server diagnostics for the open project, jumping
 * straight to the file, line, and column when a diagnostic row is selected.
 */
export function EditorProblemsBlock({
  target,
  onSelectLocation,
}: {
  target: ProjectTarget;
  onSelectLocation(relative: string, line: number, column: number): void;
}) {
  const targetKey = projectTargetKey(target);
  const byTarget = useEditorDiagnosticsStore((s) => s.byTarget);
  const statuses = useEditorDiagnosticsStore((s) => s.statuses);

  const items = useMemo(() => selectTargetDiagnostics(byTarget, targetKey), [byTarget, targetKey]);

  const runningSummary = useMemo(() => {
    const prefix = `${targetKey}::`;
    const active: string[] = [];
    for (const [key, status] of statuses.entries()) {
      if (key.startsWith(prefix) && status.state === "running") {
        active.push(lspLanguageDisplayName(status.language));
      }
    }
    return active.length > 0 ? active.join(", ") : null;
  }, [statuses, targetKey]);

  const handleSelect = (item: EditorDiagnosticItem) => {
    onSelectLocation(item.path, item.line, item.column);
  };

  return (
    <EditorErrorList
      items={items}
      onSelect={handleSelect}
      headerEnd={
        runningSummary ? (
          <Text size="caption" tone="muted">
            {runningSummary}
          </Text>
        ) : undefined
      }
    />
  );
}
