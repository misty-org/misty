import { lazyTool, ToolSuspense } from "@misty/ui";
import type { LabNoteBodyEditorProps } from "./LabNoteBodyEditor";

const LabNoteBodyEditor = lazyTool(async () => {
  const { LabNoteBodyEditor } = await import("./LabNoteBodyEditor");
  return { default: LabNoteBodyEditor };
});

export function LiveNoteBodyEditor(props: LabNoteBodyEditorProps) {
  return (
    <ToolSuspense label="Loading the note editor" what="the note editor" inline>
      <LabNoteBodyEditor {...props} />
    </ToolSuspense>
  );
}
