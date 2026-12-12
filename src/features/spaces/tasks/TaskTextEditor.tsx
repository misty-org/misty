import { pickFiles } from "@/shared/lib/file_pick";
import { Collaboration } from "@tiptap/extension-collaboration";
import { CollaborationCaret } from "@tiptap/extension-collaboration-caret";
import type { AnyExtension } from "@tiptap/core";
import { EditorContent, useEditor, type Editor } from "@tiptap/react";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import { BubbleMenu } from "@tiptap/react/menus";
import { AtSign } from "lucide-react";
import { useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Popover,
  PopoverAnchor,
  PopoverContent,
  RenameItemDialog,
  SuggestionItem,
  Text,
} from "@misty/ui";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { spaceAttachmentsAPI } from "@/features/spaces/api/attachments";
import { journalImage } from "@/features/spaces/journal/notes/components/journal_image";
import { noteSchemaExtensions } from "@/features/spaces/journal/notes/components/note_schema_extensions";
import "@/features/spaces/journal/notes/components/note_tiptap_editor.css";
import { mermaidDiagrams, taskKeyChips, type KnownTask } from "./task_editor_extensions";
import { BlockTools, blockChoices, toggleTaskItem, type Suggestion } from "./TaskBlockTools";
import { FormatTools } from "./TaskFormatTools";

export const taskFileScheme = "misty-file:";
export const artifactFileScheme = "misty-artifact:";

export interface TaskEditorHandle {
  focus(at?: "start" | "end"): void;
  clear(): void;
  setMarkdown(markdown: string): void;
  insertFiles(files: UploadedTaskFile[]): void;
  uploadFiles?(files: File[]): void;
}

/**
 * A live room for the text: the document and everyone's cursors are shared through it, so the
 * editor binds to `field` of `doc` instead of holding its own content, and `markdown` is ignored.
 */
export interface TaskEditorRoom {
  doc: Y.Doc;
  awareness: Awareness;
  field: string;
  user: { name: string; color: string };
}

function caretOf(user: Record<string, unknown>) {
  const caret = document.createElement("span");
  caret.className = "collaboration-cursor__caret";
  caret.style.borderColor = String(user.color);
  const label = document.createElement("div");
  label.className = "collaboration-cursor__label";
  label.style.backgroundColor = String(user.color);
  label.textContent = String(user.name);
  caret.append(label);
  return caret;
}

export interface UploadedTaskFile {
  id: string;
  name: string;
  image: boolean;
  source?: string;
}

function markdownEscape(text: string) {
  return text.replace(/[[\]()\\]/g, (match) => `\\${match}`);
}

export function taskFileMarkdown(file: UploadedTaskFile) {
  const name = markdownEscape(file.name);
  const source = file.source ?? `${taskFileScheme}${file.id}`;
  return file.image ? `![${name}](${source})` : `[${name}](${source})`;
}

function resolver(spaceId: string) {
  return async (source: string) => {
    if (source.startsWith(artifactFileScheme)) {
      const blob = await artifactsAPI.content(spaceId, source.slice(artifactFileScheme.length));
      const url = URL.createObjectURL(blob);
      return { url, release: () => URL.revokeObjectURL(url) };
    }
    if (!source.startsWith(taskFileScheme)) return { url: source, release: () => undefined };
    const blob = await spaceAttachmentsAPI.attachmentContent(
      spaceId,
      source.slice(taskFileScheme.length),
    );
    const url = URL.createObjectURL(blob);
    return { url, release: () => URL.revokeObjectURL(url) };
  };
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
  room,
  extraExtensions,
  onEditor,
  ref,
}: {
  extraExtensions?: AnyExtension[];
  onEditor?(editor: Editor | null): void;
  room?: TaskEditorRoom;
  mentions?: { id: string; name: string; face?: React.ReactElement }[];
  spaceId: string;
  markdown: string;
  editable: boolean;
  size: "task" | "comment" | "document";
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
  // The caller keeps `room` the same object while it is bound: a new one rebuilds the editor.
  const live = room;
  const known = useRef(knownTasks);
  const opener = useRef(onOpenTask);
  useEffect(() => {
    known.current = knownTasks;
    opener.current = onOpenTask;
  });
  const extensions = useMemo(
    () => [
      ...noteSchemaExtensions({
        image: journalImage(resolver(spaceId)),
        linkProtocols: ["misty-file", "misty-artifact"],
        collaborative: Boolean(live),
      }),
      taskKeyChips(
        () => known.current?.() ?? new Map(),
        (task) => opener.current?.(task),
      ),
      mermaidDiagrams,
      ...(extraExtensions ?? []),
      ...(live
        ? [
            Collaboration.configure({ document: live.doc, field: live.field }),
            CollaborationCaret.configure({
              provider: { awareness: live.awareness },
              user: live.user,
              render: caretOf,
            }),
          ]
        : []),
    ],
    [spaceId, live, extraExtensions],
  );
  const handlers = useRef({ onChange, onSubmit, onEscape, onFiles });
  useEffect(() => {
    handlers.current = { onChange, onSubmit, onEscape, onFiles };
  });
  const [empty, setEmpty] = useState(!markdown.trim());
  const [viewing, setViewing] = useState<{ src: string; alt: string } | null>(null);
  const [captioning, setCaptioning] = useState<{
    caption: string;
    save(caption: string): void;
  } | null>(null);
  const [mention, setMention] = useState<{
    kind: "person" | "block";
    query: string;
    from: number;
    left: number;
    top: number;
  } | null>(null);
  const [mentionAt, setMentionAt] = useState(0);
  const blocks = blockChoices(
    Boolean(onFiles),
    () =>
      void pickFiles({ title: "Attach files", multiple: true }).then((list) => {
        if (list.length && editorRef.current) upload(editorRef.current, list);
      }),
  );
  const found: Suggestion[] = mention
    ? mention.kind === "person"
      ? (mentions ?? [])
          .filter((person) => person.name.toLowerCase().includes(mention.query.toLowerCase()))
          .slice(0, 8)
          .map((person) => ({
            id: person.id,
            name: person.name,
            icon: person.face ?? AtSign,
            person: true,
          }))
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
    if (choice.person)
      current.chain().focus().insertContentAt({ from: open.from, to }, `@${choice.name} `).run();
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
      (at === undefined ? chain : chain.setTextSelection(at))
        .insertContent(text, { contentType: "markdown" })
        .run();
    });
    return true;
  };
  const editor = useEditor(
    {
      immediatelyRender: false,
      editable,
      extensions,
      ...(live ? {} : { content: markdown, contentType: "markdown" as const }),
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
          if (
            event.key.toLowerCase() === "e" &&
            (event.metaKey || event.ctrlKey) &&
            !event.shiftKey
          ) {
            current.chain().focus().toggleCode().run();
            return true;
          }
          return false;
        },
        handleDoubleClickOn: (view, _position, node, nodePosition) => {
          if (node.type.name !== "image") return false;
          const dom = view.nodeDOM(nodePosition);
          if (dom instanceof HTMLImageElement && dom.src)
            setViewing({ src: dom.src, alt: dom.alt });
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
  const editorListener = useRef(onEditor);
  useEffect(() => {
    editorListener.current = onEditor;
  });
  useEffect(() => {
    editorRef.current = editor;
    editorListener.current?.(editor);
    return () => editorListener.current?.(null);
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
      uploadFiles: (files) => {
        if (editor) upload(editor, files);
      },
      insertFiles: (files) => {
        if (!editor || !files.length) return;
        editor
          .chain()
          .focus("end")
          .insertContent(files.map(taskFileMarkdown).join("\n\n"), { contentType: "markdown" })
          .run();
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
            from !== to &&
            current.isEditable &&
            !current.isActive("image") &&
            !current.isActive("codeBlock")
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
          <BlockTools
            editor={editor}
            onViewImage={setViewing}
            onCaption={(caption, save) => setCaptioning({ caption, save })}
          />
        </BubbleMenu>
      ) : null}
      {captioning ? (
        <RenameItemDialog
          title="Caption"
          fieldLabel="Caption"
          optional
          initialName={captioning.caption}
          onConfirm={async (caption) => captioning.save(caption)}
          onClose={() => setCaptioning(null)}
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
                <img
                  src={viewing.src}
                  alt={viewing.alt}
                  className="max-h-full max-w-full object-contain"
                />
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
              getBoundingClientRect: () => new DOMRect(mention?.left ?? 0, mention?.top ?? 0, 0, 0),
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
