import type { JSONContent } from "@tiptap/core";
import {
  csvToRows,
  htmlToRows,
  markdownToRows,
  pickFile,
  type NoteApi,
} from "@features/spaces/note/noteEditor";
import { notify } from "@misty-ui/desktop";

const accepted = ".md,.markdown,.txt,.html,.htm,.csv,.tsv";

async function rowsOf(file: File): Promise<JSONContent[]> {
  const text = await file.text();
  if (/\.html?$/i.test(file.name)) return htmlToRows(text);
  if (/\.(csv|tsv)$/i.test(file.name)) return csvToRows(text);
  return markdownToRows(text);
}

/** Adds what a file says to the end of the note. */
export function importInto({ editor }: NoteApi) {
  pickFile(accepted, (file) => {
    void rowsOf(file).then(
      (rows) => {
        if (editor.isDestroyed || !rows.length) return;
        editor.chain().insertContentAt(editor.state.doc.content.size, rows).focus("end").run();
        notify({
          message: `${file.name} was added to the note`,
          action: { label: "Undo", onSelect: () => editor.commands.undo() },
        });
      },
      () => notify({ message: `${file.name} couldn't be read.`, tone: "error" }),
    );
  });
}
