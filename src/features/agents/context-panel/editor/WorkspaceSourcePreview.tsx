import { useSyncExternalStore } from "react";
import { FileEditor, type WorkspaceEditorBinding } from "./EditorPane";
import { useEditorWordWrap } from "./editor_settings";
import type { FileContent } from "@/features/agents/context-panel/files/files_api";

function observeTheme(changed: () => void) {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}

export default function WorkspaceSourcePreview({
  path,
  content,
  binding,
}: {
  path: string;
  content: FileContent;
  binding: Omit<WorkspaceEditorBinding, "theme">;
}) {
  const wordWrap = useEditorWordWrap((state) => state.value);
  const setWordWrap = useEditorWordWrap((state) => state.set);
  const theme = useSyncExternalStore(observeTheme, () =>
    document.documentElement.dataset.theme === "light" ? "light" : "dark",
  );
  return (
    <FileEditor
      path={path}
      content={content}
      workspace={{ ...binding, theme }}
      wordWrap={wordWrap}
      onToggleWordWrap={() => setWordWrap((value) => !value)}
    />
  );
}
