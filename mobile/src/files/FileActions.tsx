import { isMarkdownFile } from "@misty/work/files/file_kinds";
import { Button, IconButton } from "@misty/ui-native";
import { Ellipsis, Pencil, Redo2, Search, Undo2 } from "lucide-react-native";
import type { FileControls } from "./FilePane";

/** What a header offers for the file under it. */
export function FileActions({ relative, controls }: { relative: string; controls: FileControls }) {
  const { canEdit, isText, editing, dirty, saving, source, finding, canUndo, canRedo, edit, save, undo, redo, find, setSource, openMore } = controls;
  if (editing)
    return (
      <>
        <IconButton label="More" icon={Ellipsis} onPress={openMore} />
        <IconButton label="Undo" icon={Undo2} disabled={!canUndo} onPress={undo} />
        <IconButton label="Redo" icon={Redo2} disabled={!canRedo} onPress={redo} />
        <Button label={dirty ? "Save" : "Done"} variant="primary" busy={saving} className="mr-1 ml-1" onPress={() => (dirty ? void save() : edit(false))} />
      </>
    );
  if (!isText) return null;
  return (
    <>
      {canEdit && source ? <IconButton label="Find in this file" icon={Search} active={finding} onPress={find} /> : null}
      {canEdit && source ? <IconButton label="More" icon={Ellipsis} onPress={openMore} /> : null}
      {canEdit && isMarkdownFile(relative) ? <Button size="sm" variant="quiet" label={source ? "Read" : "Source"} onPress={() => setSource(!source)} /> : null}
      {dirty ? <Button size="sm" variant="secondary" label="Save" busy={saving} onPress={() => void save()} /> : null}
      {canEdit ? <IconButton label="Edit" icon={Pencil} onPress={() => edit(true)} /> : null}
    </>
  );
}
