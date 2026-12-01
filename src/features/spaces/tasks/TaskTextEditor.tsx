import { EditorContent, useEditor, useEditorState, type Editor } from "@tiptap/react";
import { BubbleMenu } from "@tiptap/react/menus";
import {
  AtSign,
  Bold,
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
  Code,
  Heading2,
  Italic,
  Link2,
  List,
  ListChecks,
  ListOrdered,
  Quote,
  SquareCode,
  Strikethrough,
} from "lucide-react";
import { useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  FileInput,
  FormatBar,
  FormatBarGap,
  FormatButton,
  Input,
  OptionSelect,
  Popover,
  PopoverAnchor,
  PopoverContent,
  SuggestionItem,
  Text,
} from "@misty/ui";
import { spaceAttachmentsApi } from "../api/attachments";
import { journalImage } from "../journal/notes/components/journal_image";
import { noteSchemaExtensions } from "../journal/notes/components/note_schema_extensions";
import "../journal/notes/components/note_tiptap_editor.css";
import { codeLanguageIds } from "@/shared/lib/highlight/code_languages";
import { mermaidDiagrams, taskKeyChips, type KnownTask } from "./task_editor_extensions";

export const taskFileScheme = "misty-file:";

export interface TaskEditorHandle {
  focus(at?: "start" | "end"): void;
  clear(): void;
  setMarkdown(markdown: string): void;
  insertFiles(files: UploadedTaskFile[]): void;
}

export interface UploadedTaskFile {
  id: string;
  name: string;
  image: boolean;
}

function markdownEscape(text: string) {
  return text.replace(/[[\]()\\]/g, (match) => `\\${match}`);
}

export function taskFileMarkdown(file: UploadedTaskFile) {
  const name = markdownEscape(file.name);
  return file.image ? `![${name}](${taskFileScheme}${file.id})` : `[${name}](${taskFileScheme}${file.id})`;
}

function resolver(spaceId: string) {
  return async (source: string) => {
    if (!source.startsWith(taskFileScheme)) return { url: source, release: () => undefined };
    const blob = await spaceAttachmentsApi.attachmentContent(spaceId, source.slice(taskFileScheme.length));
    const url = URL.createObjectURL(blob);
    return { url, release: () => URL.revokeObjectURL(url) };
  };
}

function FormatTools({ editor }: { editor: Editor }) {
  const [linking, setLinking] = useState<string | null>(null);
  const active = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      bold: current.isActive("bold"),
      italic: current.isActive("italic"),
      strike: current.isActive("strike"),
      code: current.isActive("code"),
      link: current.isActive("link"),
      heading: current.isActive("heading", { level: 2 }),
      bullet: current.isActive("bulletList"),
      ordered: current.isActive("orderedList"),
      tasks: current.isActive("taskList"),
      quote: current.isActive("blockquote"),
      block: current.isActive("codeBlock"),
    }),
  });
  const chain = () => editor.chain().focus();
  if (linking !== null)
    return (
      <FormatBar label="Link">
        <div className="w-60">
          <Input
            variant="compact"
            autoFocus
            value={linking}
            placeholder="Paste a link"
            aria-label="Link"
            onChange={(event) => setLinking(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                const raw = linking.trim();
                const href = !raw ? "" : /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
                if (href) chain().extendMarkRange("link").setLink({ href }).run();
                else chain().extendMarkRange("link").unsetLink().run();
                setLinking(null);
              } else if (event.key === "Escape") {
                event.preventDefault();
                setLinking(null);
                editor.commands.focus();
              }
            }}
          />
        </div>
      </FormatBar>
    );
  return (
    <FormatBar label="Format text">
      <FormatButton label="Heading" pressed={active.heading} onPress={() => chain().toggleHeading({ level: 2 }).run()}>
        <Heading2 />
      </FormatButton>
      <FormatButton label="Bulleted list" shortcut="⌘⇧8" pressed={active.bullet} onPress={() => chain().toggleBulletList().run()}>
        <List />
      </FormatButton>
      <FormatButton label="Numbered list" shortcut="⌘⇧9" pressed={active.ordered} onPress={() => chain().toggleOrderedList().run()}>
        <ListOrdered />
      </FormatButton>
      <FormatButton label="Checklist" shortcut="⌘⇧7" pressed={active.tasks} onPress={() => chain().toggleTaskList().run()}>
        <ListChecks />
      </FormatButton>
      <FormatButton label="Quote" pressed={active.quote} onPress={() => chain().toggleBlockquote().run()}>
        <Quote />
      </FormatButton>
      <FormatButton label="Code block" pressed={active.block} onPress={() => chain().toggleCodeBlock().run()}>
        <SquareCode />
      </FormatButton>
      <FormatBarGap />
      <FormatButton label="Bold" shortcut="⌘B" pressed={active.bold} onPress={() => chain().toggleBold().run()}>
        <Bold />
      </FormatButton>
      <FormatButton label="Italic" shortcut="⌘I" pressed={active.italic} onPress={() => chain().toggleItalic().run()}>
        <Italic />
      </FormatButton>
      <FormatButton label="Strikethrough" shortcut="⌘⇧X" pressed={active.strike} onPress={() => chain().toggleStrike().run()}>
        <Strikethrough />
      </FormatButton>
      <FormatButton label="Code" shortcut="⌘E" pressed={active.code} onPress={() => chain().toggleCode().run()}>
        <Code />
      </FormatButton>
      <FormatButton
        label="Link"
        shortcut="⌘K"
        pressed={active.link}
        onPress={() => setLinking((editor.getAttributes("link").href as string | undefined) ?? "")}
      >
        <Link2 />
      </FormatButton>
    </FormatBar>
  );
}

interface Suggestion {
  id: string;
  name: string;
  detail?: string;
  icon: React.ComponentType | React.ReactElement;
  person?: boolean;
  run?(editor: Editor): void;
}

function blockChoices(files: boolean, pickFiles: () => void): Suggestion[] {
  const list: Suggestion[] = [
    { id: "text", name: "Text", detail: "⌘⌥0", icon: Pilcrow, run: (editor) => editor.chain().focus().setParagraph().run() },
    { id: "heading", name: "Heading", detail: "⌘⌥2", icon: Heading2, run: (editor) => editor.chain().focus().setHeading({ level: 2 }).run() },
    { id: "bullets", name: "Bulleted list", detail: "⌘⇧8", icon: List, run: (editor) => editor.chain().focus().toggleBulletList().run() },
    { id: "todo", name: "To-do list", detail: "⌘⇧7", icon: ListChecks, run: (editor) => editor.chain().focus().toggleTaskList().run() },
    { id: "numbers", name: "Numbered list", detail: "⌘⇧9", icon: ListOrdered, run: (editor) => editor.chain().focus().toggleOrderedList().run() },
    { id: "quote", name: "Quote", detail: "⌥⇧.", icon: Quote, run: (editor) => editor.chain().focus().toggleBlockquote().run() },
    { id: "code", name: "Code block", detail: "⌘⇧\\", icon: SquareCode, run: (editor) => editor.chain().focus().toggleCodeBlock().run() },
    {
      id: "table",
      name: "Table",
      icon: TableIcon,
      run: (editor) => editor.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run(),
    },
  ];
  if (files) list.push({ id: "file", name: "File", detail: "⌘⇧U", icon: FileUp, run: () => pickFiles() });
  return list;
}

function BlockTools({
  editor,
  onViewImage,
}: {
  editor: Editor;
  onViewImage(image: { src: string; alt: string }): void;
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
      chain()
        .updateAttributes("image", { width: next, height: null, title: next ? `w=${next}` : null })
        .run();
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
        <FormatButton
          label="View"
          onPress={() => {
            const { from } = editor.state.selection;
            const dom = editor.view.nodeDOM(from);
            if (dom instanceof HTMLImageElement && dom.src) onViewImage({ src: dom.src, alt: dom.alt });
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
              chain().updateAttributes("codeBlock", { language: language === "auto" ? null : language }).run()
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

function toggleTaskItem(editor: Editor) {
  const { $from } = editor.state.selection;
  for (let depth = $from.depth; depth > 0; depth--) {
    const node = $from.node(depth);
    if (node.type.name === "taskItem") {
      const at = $from.before(depth);
      editor.view.dispatch(
        editor.state.tr.setNodeMarkup(at, undefined, { ...node.attrs, checked: !node.attrs.checked }),
      );
      return true;
    }
  }
  return false;
}

export function TaskTextEditor({
  spaceId,
  markdown,
  editable,
  size,
  label,
  placeholder,
  autoFocus = false,
  onChange,
  onSubmit,
  onEscape,
  onFiles,
  mentions,
  knownTasks,
  onOpenTask,
  ref,
}: {
  mentions?: { id: string; name: string; face?: React.ReactElement }[];
  spaceId: string;
  markdown: string;
  editable: boolean;
  size: "task" | "comment";
  label: string;
  placeholder?: string;
  autoFocus?: boolean;
  onChange?(markdown: string): void;
  onSubmit?(): void;
  onEscape?(): void;
  onFiles?(files: File[]): Promise<UploadedTaskFile[]>;
  knownTasks?(): Map<string, KnownTask>;
  onOpenTask?(task: KnownTask): void;
  ref?: React.Ref<TaskEditorHandle>;
}) {
  const known = useRef(knownTasks);
  const opener = useRef(onOpenTask);
  useEffect(() => {
    known.current = knownTasks;
    opener.current = onOpenTask;
  });
  const extensions = useMemo(
    () => [
      ...noteSchemaExtensions({ image: journalImage(resolver(spaceId)), linkProtocols: ["misty-file"] }),
      taskKeyChips(
        () => known.current?.() ?? new Map(),
        (task) => opener.current?.(task),
      ),
      mermaidDiagrams,
    ],
    [spaceId],
  );
  const handlers = useRef({ onChange, onSubmit, onEscape, onFiles });
  useEffect(() => {
    handlers.current = { onChange, onSubmit, onEscape, onFiles };
  });
  const [empty, setEmpty] = useState(!markdown.trim());
  const [viewing, setViewing] = useState<{ src: string; alt: string } | null>(null);
  const [mention, setMention] = useState<{
    kind: "person" | "block";
    query: string;
    from: number;
    left: number;
    top: number;
  } | null>(null);
  const [mentionAt, setMentionAt] = useState(0);
  const filePicker = useRef<HTMLInputElement>(null);
  const blocks = blockChoices(Boolean(onFiles), () => filePicker.current?.click());
  const found: Suggestion[] = mention
    ? mention.kind === "person"
      ? (mentions ?? [])
          .filter((person) => person.name.toLowerCase().includes(mention.query.toLowerCase()))
          .slice(0, 8)
          .map((person) => ({ id: person.id, name: person.name, icon: person.face ?? AtSign, person }))
      : blocks.filter((block) => block.name.toLowerCase().includes(mention.query.toLowerCase()))
    : [];
  const mentionState = useRef<{ open: typeof mention; at: number; list: Suggestion[] }>({
    open: null,
    at: 0,
    list: [],
  });
  useEffect(() => {
    mentionState.current = { open: mention, at: mentionAt, list: found };
  });
  const pickMention = (choice: Suggestion) => {
    const current = editorRef.current;
    const open = mentionState.current.open;
    if (!current || !open) return;
    const to = current.state.selection.from;
    if (choice.person) current.chain().focus().insertContentAt({ from: open.from, to }, `@${choice.name} `).run();
    else {
      current.chain().focus().deleteRange({ from: open.from, to }).run();
      choice.run?.(current);
    }
    setMention(null);
  };
  const editorRef = useRef<Editor | null>(null);
  const upload = (editor: Editor, files: File[], at?: number) => {
    const send = handlers.current.onFiles;
    if (!send || !files.length) return false;
    void send(files).then((made) => {
      if (!made.length) return;
      const text = made.map(taskFileMarkdown).join("\n\n");
      const chain = editor.chain().focus();
      (at === undefined ? chain : chain.setTextSelection(at)).insertContent(text, { contentType: "markdown" }).run();
    });
    return true;
  };
  const editor = useEditor(
    {
      immediatelyRender: false,
      editable,
      extensions,
      content: markdown,
      contentType: "markdown",
      autofocus: autoFocus ? "end" : false,
      editorProps: {
        attributes: {
          autocomplete: "off",
          autocorrect: "on",
          autocapitalize: "sentences",
          spellcheck: "true",
          "aria-label": label,
          class: "misty-tiptap-prosemirror",
          "data-size": size,
          "data-misty-window-drag-block": "true",
        },
        handleKeyDown: (_view, event) => {
          const current = editorRef.current;
          if (!current) return false;
          const open = mentionState.current;
          if (open.open && open.list?.length) {
            if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              const step = event.key === "ArrowDown" ? 1 : -1;
              setMentionAt((open.at + step + open.list.length) % open.list.length);
              return true;
            }
            if (event.key === "Enter" || event.key === "Tab") {
              pickMention(open.list[open.at] ?? open.list[0]);
              return true;
            }
            if (event.key === "Escape") {
              setMention(null);
              return true;
            }
          }
          if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
            if (handlers.current.onSubmit) {
              handlers.current.onSubmit();
              return true;
            }
            return toggleTaskItem(current);
          }
          if (event.key === "Escape" && handlers.current.onEscape) {
            handlers.current.onEscape();
            return true;
          }
          if (event.key.toLowerCase() === "e" && (event.metaKey || event.ctrlKey) && !event.shiftKey) {
            current.chain().focus().toggleCode().run();
            return true;
          }
          return false;
        },
        handleDoubleClickOn: (view, _position, node, nodePosition) => {
          if (node.type.name !== "image") return false;
          const dom = view.nodeDOM(nodePosition);
          if (dom instanceof HTMLImageElement && dom.src) setViewing({ src: dom.src, alt: dom.alt });
          return true;
        },
        handlePaste: (_view, event) => {
          const files = Array.from(event.clipboardData?.files ?? []);
          return editorRef.current ? upload(editorRef.current, files) : false;
        },
        handleDrop: (view, event) => {
          const files = Array.from((event as DragEvent).dataTransfer?.files ?? []);
          if (!files.length || !editorRef.current) return false;
          const at = view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
          event.preventDefault();
          return upload(editorRef.current, files, at);
        },
      },
      onUpdate: ({ editor: updated }) => {
        setEmpty(updated.isEmpty);
        handlers.current.onChange?.(updated.getMarkdown());
      },
      onSelectionUpdate: ({ editor: updated }) => {
        const { from, empty: collapsed } = updated.state.selection;
        if (!collapsed || updated.isActive("codeBlock")) {
          setMention(null);
          return;
        }
        const before = updated.state.doc.textBetween(Math.max(0, from - 40), from, "\n", "\n");
        const slash = before.match(/(?:^|\s)\/([\p{L} ]{0,20})$/u);
        const at = before.match(/(?:^|\s)@([\p{L}\p{N}._-]{0,30})$/u);
        const match = slash ?? at;
        if (!match) {
          setMention(null);
          return;
        }
        const coords = updated.view.coordsAtPos(from);
        setMention({
          kind: slash ? "block" : "person",
          query: match[1],
          from: from - match[1].length - 1,
          left: coords.left,
          top: coords.bottom,
        });
        setMentionAt(0);
      },
    },
    [extensions],
  );
  useEffect(() => {
    editorRef.current = editor;
  }, [editor]);
  useEffect(() => editor?.setEditable(editable, false), [editor, editable]);
  useImperativeHandle(
    ref,
    () => ({
      focus: (at = "end") => editor?.commands.focus(at),
      clear: () => {
        editor?.commands.clearContent(true);
        setEmpty(true);
      },
      setMarkdown: (next) => {
        if (!editor || editor.getMarkdown() === next) return;
        editor.commands.setContent(next, { contentType: "markdown", emitUpdate: false });
        setEmpty(!next.trim());
      },
      insertFiles: (files) => {
        if (!editor || !files.length) return;
        editor.chain().focus("end").insertContent(files.map(taskFileMarkdown).join("\n\n"), { contentType: "markdown" }).run();
      },
    }),
    [editor],
  );
  return (
    <div className="relative min-w-0">
      {empty && placeholder ? (
        <Text size="body" tone="muted" className="pointer-events-none absolute top-0 left-0">
          {placeholder}
        </Text>
      ) : null}
      {editor && editable ? (
        <BubbleMenu
          editor={editor}
          shouldShow={({ editor: current, from, to }) =>
            from !== to && current.isEditable && !current.isActive("image") && !current.isActive("codeBlock")
          }
        >
          <FormatTools editor={editor} />
        </BubbleMenu>
      ) : null}
      {editor && editable ? (
        <BubbleMenu
          editor={editor}
          pluginKey="taskBlockTools"
          shouldShow={({ editor: current, from, to }) =>
            current.isEditable &&
            (current.isActive("image") ||
              (from === to && (current.isActive("table") || current.isActive("codeBlock"))))
          }
        >
          <BlockTools editor={editor} onViewImage={setViewing} />
        </BubbleMenu>
      ) : null}
      {onFiles ? (
        <FileInput
          ref={filePicker}
          multiple
          onChange={(event) => {
            const files = Array.from(event.target.files ?? []);
            event.target.value = "";
            if (editorRef.current) upload(editorRef.current, files);
          }}
        />
      ) : null}
      {viewing ? (
        <Dialog open onOpenChange={(open) => (open ? undefined : setViewing(null))}>
          <DialogContent size="media" tone="page">
            <DialogHeader>
              <DialogTitle>{viewing.alt || "Picture"}</DialogTitle>
            </DialogHeader>
            <DialogBody>
              <div className="grid min-h-full place-items-center p-4">
                <img src={viewing.src} alt={viewing.alt} className="max-h-full max-w-full object-contain" />
              </div>
            </DialogBody>
          </DialogContent>
        </Dialog>
      ) : null}
      <EditorContent editor={editor} role="presentation" />
      <Popover open={Boolean(mention && found.length)}>
        <PopoverAnchor
          virtualRef={{
            current: {
              getBoundingClientRect: () =>
                new DOMRect(mention?.left ?? 0, mention?.top ?? 0, 0, 0),
            },
          }}
        />
        <PopoverContent
          kind="list"
          size="sm"
          align="start"
          onOpenAutoFocus={(event) => event.preventDefault()}
          onCloseAutoFocus={(event) => event.preventDefault()}
        >
          <div
            role="listbox"
            aria-label={mention?.kind === "block" ? "Blocks" : "People to mention"}
            className="grid gap-px"
          >
            {found.map((choice, index) => (
              <SuggestionItem
                key={choice.id}
                icon={choice.icon}
                label={choice.name}
                detail={choice.detail}
                selected={index === mentionAt}
                onPointerDown={(event) => {
                  event.preventDefault();
                  pickMention(choice);
                }}
              />
            ))}
          </div>
        </PopoverContent>
      </Popover>
    </div>
  );
}
