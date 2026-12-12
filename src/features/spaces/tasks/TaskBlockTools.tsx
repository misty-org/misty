import { useEditorState, type Editor } from "@tiptap/react";
import {
  Captions,
  Maximize2,
  Minimize2,
  RotateCcw,
  Square,
  Columns2,
  Expand,
  FileUp,
  Pilcrow,
  Rows2,
  Table as TableIcon,
  Trash2,
  ArrowDownToLine,
  ArrowLeftToLine,
  ArrowRightToLine,
  ArrowUpToLine,
  Heading2,
  List,
  ListChecks,
  ListOrdered,
  Quote,
  SquareCode,
} from "lucide-react";
import { FormatBar, FormatBarGap, FormatButton, OptionSelect } from "@misty/ui";
import { codeLanguageIds } from "@/shared/lib/highlight/code_languages";
import {
  imageTitle,
  readImageTitle,
} from "@/features/spaces/journal/notes/components/journal_image";

export interface Suggestion {
  id: string;
  name: string;
  detail?: string;
  icon: React.ComponentType | React.ReactElement;
  person?: boolean;
  run?(editor: Editor): void;
}

export function blockChoices(files: boolean, pickFiles: () => void): Suggestion[] {
  const list: Suggestion[] = [
    {
      id: "text",
      name: "Text",
      detail: "⌘⌥0",
      icon: Pilcrow,
      run: (editor) => editor.chain().focus().setParagraph().run(),
    },
    {
      id: "heading",
      name: "Heading",
      detail: "⌘⌥2",
      icon: Heading2,
      run: (editor) => editor.chain().focus().setHeading({ level: 2 }).run(),
    },
    {
      id: "bullets",
      name: "Bulleted list",
      detail: "⌘⇧8",
      icon: List,
      run: (editor) => editor.chain().focus().toggleBulletList().run(),
    },
    {
      id: "todo",
      name: "To-do list",
      detail: "⌘⇧7",
      icon: ListChecks,
      run: (editor) => editor.chain().focus().toggleTaskList().run(),
    },
    {
      id: "numbers",
      name: "Numbered list",
      detail: "⌘⇧9",
      icon: ListOrdered,
      run: (editor) => editor.chain().focus().toggleOrderedList().run(),
    },
    {
      id: "quote",
      name: "Quote",
      detail: "⌥⇧.",
      icon: Quote,
      run: (editor) => editor.chain().focus().toggleBlockquote().run(),
    },
    {
      id: "code",
      name: "Code block",
      detail: "⌘⇧\\",
      icon: SquareCode,
      run: (editor) => editor.chain().focus().toggleCodeBlock().run(),
    },
    {
      id: "table",
      name: "Table",
      icon: TableIcon,
      run: (editor) =>
        editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
    },
  ];
  if (files)
    list.push({ id: "file", name: "File", detail: "⌘⇧U", icon: FileUp, run: () => pickFiles() });
  return list;
}

export function BlockTools({
  editor,
  onViewImage,
  onCaption,
}: {
  editor: Editor;
  onViewImage(image: { src: string; alt: string }): void;
  onCaption?(caption: string, save: (caption: string) => void): void;
}) {
  const active = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      image: current.isActive("image"),
      table: current.isActive("table"),
      code: current.isActive("codeBlock"),
      language: String(current.getAttributes("codeBlock").language ?? ""),
    }),
  });
  const chain = () => editor.chain().focus();
  if (active.image) {
    const size = (share: number | null) => {
      const width = editor.view.dom.clientWidth;
      const next = share === null ? null : Math.max(80, Math.round(width * share));
      const caption = readImageTitle(editor.getAttributes("image").title).caption;
      chain()
        .updateAttributes("image", { width: next, height: null, title: imageTitle(next, caption) })
        .run();
    };
    const editCaption = () => {
      const titled = readImageTitle(editor.getAttributes("image").title);
      onCaption?.(titled.caption, (caption) =>
        chain()
          .updateAttributes("image", { title: imageTitle(titled.width, caption) })
          .run(),
      );
    };
    return (
      <FormatBar label="Picture">
        <FormatButton label="Small" onPress={() => size(0.25)}>
          <Minimize2 />
        </FormatButton>
        <FormatButton label="Medium" onPress={() => size(0.5)}>
          <Square />
        </FormatButton>
        <FormatButton label="Large" onPress={() => size(1)}>
          <Maximize2 />
        </FormatButton>
        <FormatButton label="Original size" onPress={() => size(null)}>
          <RotateCcw />
        </FormatButton>
        <FormatBarGap />
        {onCaption ? (
          <FormatButton label="Caption" onPress={editCaption}>
            <Captions />
          </FormatButton>
        ) : null}
        <FormatButton
          label="View"
          onPress={() => {
            const { from } = editor.state.selection;
            const dom = editor.view.nodeDOM(from);
            if (dom instanceof HTMLImageElement && dom.src)
              onViewImage({ src: dom.src, alt: dom.alt });
          }}
        >
          <Expand />
        </FormatButton>
      </FormatBar>
    );
  }
  if (active.code)
    return (
      <FormatBar label="Code block">
        <div className="w-44">
          <OptionSelect
            value={active.language || "auto"}
            onValueChange={(language) =>
              chain()
                .updateAttributes("codeBlock", { language: language === "auto" ? null : language })
                .run()
            }
            options={[
              { value: "auto", label: "Plain text" },
              { value: "mermaid", label: "Mermaid diagram" },
              ...codeLanguageIds.map((id) => ({ value: id, label: id })),
            ]}
          />
        </div>
      </FormatBar>
    );
  return (
    <FormatBar label="Table">
      <FormatButton label="Row above" onPress={() => chain().addRowBefore().run()}>
        <ArrowUpToLine />
      </FormatButton>
      <FormatButton label="Row below" onPress={() => chain().addRowAfter().run()}>
        <ArrowDownToLine />
      </FormatButton>
      <FormatButton label="Column before" onPress={() => chain().addColumnBefore().run()}>
        <ArrowLeftToLine />
      </FormatButton>
      <FormatButton label="Column after" onPress={() => chain().addColumnAfter().run()}>
        <ArrowRightToLine />
      </FormatButton>
      <FormatBarGap />
      <FormatButton label="Delete row" onPress={() => chain().deleteRow().run()}>
        <Rows2 />
      </FormatButton>
      <FormatButton label="Delete column" onPress={() => chain().deleteColumn().run()}>
        <Columns2 />
      </FormatButton>
      <FormatButton label="Delete table" onPress={() => chain().deleteTable().run()}>
        <Trash2 />
      </FormatButton>
    </FormatBar>
  );
}

export function toggleTaskItem(editor: Editor) {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth > 0; depth--) {
    const node = $from.node(depth);
    if (node.type.name === "taskItem") {
      const at = $from.before(depth);
      editor.view.dispatch(
        editor.state.tr.setNodeMarkup(at, undefined, {
          ...node.attrs,
          checked: !node.attrs.checked,
        }),
      );
      return true;
    }
  }
  return false;
}
