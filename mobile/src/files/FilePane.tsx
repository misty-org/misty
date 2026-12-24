import { isMarkdownFile } from "@misty/work/files/file_kinds";
import type { WorkspaceContents } from "@misty/work/files/workspace_files";
import { tapped, type Held } from "@misty/work/keys/held_keys";
import { useAgentReviewStore } from "@misty/work/project/agent_review_store";
import type { CodePlace } from "@misty/work/project/lsp_replies";
import { mayAskModel } from "@misty/work/project/editor_ai";
import { documentPath, isUnsaved } from "@misty/work/project/open_documents";
import { serverOf } from "@misty/work/project/remote_folder";
import {
  ActionSheet,
  BottomSheet,
  ConfirmSheet,
  EmptyState,
  IconButton,
  InlineEditBox,
  KeyboardPage,
  Markdown,
  Notice,
  PaneLoading,
  ReviewBar,
  SearchField,
  Text,
  TextField,
} from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { ArrowRight, ChevronDown, ChevronUp, CircleHelp, FileSearch, MessageSquarePlus, PenLine, TextCursorInput, WandSparkles, WrapText, X } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ScrollView, View } from "react-native";
import type { CodeSelection } from "../../../packages/code/src/bridge";
import { useCodeHelp } from "@/editor/code_help";
import { DocumentEditor, type AskedOfApp, type DocumentEditorHandle, type EditorState, type FoundState } from "@/editor/DocumentEditor";
import { documents, useAgentsIn, useDocuments, useFollowFile, useProjectOnline } from "@/editor/documents";
import { useEditorAi } from "@/editor/editor_ai";
import { projectAt } from "@/editor/projects";
import { useDoing } from "@/model/asked";
import { reasonOf } from "@/model/reason";
import { BinaryFile } from "./BinaryFile";
import { CodeKeys } from "./CodeKeys";
import { FoundPlaces } from "./FoundPlaces";
import { HelpNotice } from "./HelpNotice";
import { SaveConflict } from "./SaveConflict";
import { toggleWordWrap, useWordWrap } from "./word_wrap";

/** The largest file that isn't text and is still shown here. */
const largest = 20 * 1024 * 1024;
/** Three bytes are four letters, so pieces of this size can be put behind each other. */
const piece = 192 * 1024;

/** What a page's own header can show and do about the file in the pane. */
export type FileControls = {
  /** Its text can be changed here. */
  canEdit: boolean;
  isText: boolean;
  editing: boolean;
  dirty: boolean;
  saving: boolean;
  source: boolean;
  finding: boolean;
  canUndo: boolean;
  canRedo: boolean;
  edit: (on: boolean) => void;
  save: () => Promise<boolean>;
  undo: () => void;
  redo: () => void;
  find: () => void;
  setSource: (on: boolean) => void;
  /** Wrapping, AI and code help. */
  openMore: () => void;
};

const linesOf = ({ startLine, endLine }: CodeSelection) => (startLine === endLine ? `Line ${startLine}` : `Lines ${startLine}–${endLine}`);

async function readBytes(project: string, relative: string, size: number) {
  if (size > largest) return undefined;
  const access = projectAt(project);
  let data = "";
  let version: string | undefined;
  for (let at = 0; at < size; at += piece) {
    const part = await access.readBytes(relative, at, piece);
    if (version !== undefined && part.version !== version) throw new Error("This file changed while it was read. Try again.");
    version = part.version;
    data += part.base64;
  }
  return data;
}

/** A file in a project: its text to edit with code help and an agent's edits to decide about, or what else it holds. */
export function FilePane({
  project,
  relative,
  line,
  goes,
  computer,
  startEditing,
  header,
  onOpen,
  onAsk,
  onOther,
}: {
  /** The project's address. */
  project: string;
  relative: string;
  line?: number;
  /** Counts how often `line` was asked for, for a pane that is already open. */
  goes?: number;
  /** The name of the computer it is on. */
  computer: string;
  startEditing?: boolean;
  header: (controls: FileControls) => ReactNode;
  /** Opens another place, such as where something is defined. */
  onOpen: (place: { relative: string; line?: number }) => void;
  /** Asks an agent about a part of the file, or to change it as `instruction` says. Left out where there is no chat to ask in. */
  onAsk?: (selection: CodeSelection, instruction?: string) => void;
  /** A shortcut for something the page around it has. */
  onOther?: (to: Extract<AskedOfApp, "open" | "search">) => void;
}) {
  const path = documentPath(project, relative);
  const document = useDocuments((state) => state.documents.get(path));
  const review = useAgentReviewStore((state) => state.reviews.get(path));
  const online = useProjectOnline(project);
  const [other, setOther] = useState<WorkspaceContents>();
  const [unread, setUnread] = useState<string>();
  const [broken, setBroken] = useState<string>();
  const [editing, setEditing] = useState(Boolean(startEditing));
  const [source, setSource] = useState(!isMarkdownFile(relative) || line !== undefined || Boolean(startEditing));
  const [state, setState] = useState<EditorState>({ canUndo: false, canRedo: false });
  const [finding, setFinding] = useState(false);
  const [words, setWords] = useState("");
  const [found, setFound] = useState<FoundState>();
  const [held, setHeld] = useState<Held>({});
  const [comparing, setComparing] = useState(false);
  const [sheet, setSheet] = useState<"more" | "rename">();
  const [name, setName] = useState({ old: "", next: "" });
  const [described, setDescribed] = useState<string>();
  const [places, setPlaces] = useState<{ title: string; list: CodePlace[] }>();
  const [said, setSaid] = useState<string>();
  /** The code that is about to be changed with AI. */
  const [inline, setInline] = useState<{ selection: CodeSelection; busy?: boolean; problem?: string }>();
  const [instruction, setInstruction] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  const wrap = useWordWrap((store) => store.wrap);
  const ai = useEditorAi((store) => store.settings);
  const hasKey = useEditorAi((store) => Boolean(store.hasKey));
  const viaModel = mayAskModel("inlineEdit", hasKey, relative, ai);
  const rewrites = Boolean(document) && ai.inlineEditEnabled && (viaModel || Boolean(onAsk));
  const editor = useRef<DocumentEditorHandle>(null);
  const help = useCodeHelp(project, relative, Boolean(document));
  const helps = Boolean(help.running && help.language);
  useAgentsIn(project);
  useFollowFile(document ? path : undefined, online);

  const read = useCallback(async () => {
    setUnread(undefined);
    try {
      const file = await documents.open(project, relative);
      const isText = file.kind === "text";
      if (isText && !file.truncated) return setOther(undefined);
      const data = isText ? undefined : await readBytes(project, relative, file.size);
      setOther({ kind: file.kind, text: file.text ?? undefined, data, size: file.size, changedAt: file.mtimeMs, truncated: file.truncated });
    } catch (error) {
      setUnread(reasonOf(error));
    }
  }, [project, relative]);
  // It is read again once its computer is back.
  useEffect(() => void read(), [online, read]);

  useEffect(() => {
    if (!goes || !line) return;
    setSource(true);
    editor.current?.show(line);
  }, [goes, line]);

  const dirty = document ? isUnsaved(document) : false;
  const save = async () => {
    await editor.current?.flush();
    if (await documents.save(path)) {
      editor.current?.saved();
      return true;
    }
    const now = documents.get(path);
    if (now?.overlaps) setComparing(true);
    return false;
  };
  const hold = (next: Held) => {
    setHeld(next);
    editor.current?.hold(next);
  };
  const edit = (on: boolean) => {
    if (on) setSource(true);
    else hold({});
    setEditing(on);
  };
  const stopFinding = () => {
    setFinding(false);
    setWords("");
    editor.current?.find("");
    if (editing) editor.current?.focus(true);
  };
  const controls: FileControls = {
    canEdit: Boolean(document),
    isText: Boolean(document) || other?.kind === "text",
    editing,
    dirty,
    saving: Boolean(document?.saving),
    source,
    finding,
    ...state,
    edit,
    save,
    undo: () => editor.current?.undo(),
    redo: () => editor.current?.redo(),
    find: () => (finding ? stopFinding() : (setSource(true), setFinding(true))),
    setSource: (on) => {
      stopFinding();
      setSource(on);
    },
    openMore: () => setSheet("more"),
  };
  const asked = (to: AskedOfApp) => {
    if (to === "save") return dirty && !document?.saving ? void save() : undefined;
    if (to === "find") return setFinding(true);
    if (to === "paste") return void Clipboard.getStringAsync().then((text) => text && editor.current?.paste(text));
    if (to === "rewrite") return rewrites ? editor.current?.selected("rewrite") : undefined;
    if (to === "ask") return onAsk ? editor.current?.selected("ask") : undefined;
    if (to === "open" || to === "search") return onOther?.(to);
  };
  const go = (place: CodePlace) =>
    place.relative ? onOpen({ relative: place.relative, line: place.line }) : setSaid("This is defined outside the project, so Misty can’t open it.");
  const stopEditing = () => {
    editor.current?.stopRewriting();
    // The first press only stops the model, so the words can be changed.
    setInline((now) => (now?.busy ? { selection: now.selection } : undefined));
  };
  const rewrite = () => {
    if (!inline) return;
    if (viaModel) {
      setInline({ selection: inline.selection, busy: true });
      return editor.current?.rewrite(instruction.trim());
    }
    editor.current?.stopRewriting();
    setInline(undefined);
    setInstruction("");
    onAsk?.(inline.selection, instruction.trim());
  };
  const undoEdits = () =>
    void run("review", async () => {
      await editor.current?.flush();
      await documents.undoAgentEdits(project, relative);
    });
  const wrong = problem ?? document?.problem;
  // Where the file is and its code runs, which is a server when the computer only reaches it.
  const holder = serverOf(project) ?? computer;
  const waits = document?.waiting ? `${(online && serverOf(project)) || computer} is asleep or offline. What you saved is sent when it’s back.` : undefined;

  const body = () => {
    if (broken) return <EmptyState title={broken} />;
    if (!document && !other) return <PaneLoading label="Reading the file" problem={unread} onRetry={() => void read()} />;
    if (!document && other && other.kind !== "text") return <BinaryFile path={relative} contents={other} computer={holder} />;
    if (!document && other)
      return (
        <ScrollView className="flex-1" contentContainerClassName="p-3 pb-12">
          <Notice message="Only the start of this file is shown, so it can’t be changed here." className="mb-3" />
          <Text mono selectable size="caption">{other.text ?? ""}</Text>
        </ScrollView>
      );
    return (
      <>
        {source ? null : (
          <ScrollView className="flex-1" contentContainerClassName="px-4 pt-4 pb-12">
            <Markdown text={document?.text ?? ""} />
          </ScrollView>
        )}
        {/* It keeps its place while the page is read. */}
        <View className={source ? "flex-1" : "hidden"}>
          <DocumentEditor
            ref={editor}
            path={path}
            line={line}
            editing={editing}
            wrap={wrap}
            help={helps ? (help.language ?? undefined) : undefined}
            onState={({ canUndo, canRedo }) => setState({ canUndo, canRedo })}
            onFound={setFound}
            onHeld={setHeld}
            onAsked={asked}
            onCopied={(text) => void Clipboard.setStringAsync(text)}
            onPlaces={(of, list) => {
              const [only] = list;
              if (!only) return setSaid(of === "definition" ? "No definition found." : "No references found.");
              if (of === "definition" && list.length === 1) return go(only);
              setPlaces({ title: of === "definition" ? "Definitions" : "References", list });
            }}
            onDescribed={(text) => (text ? setDescribed(text) : setSaid("There is nothing to say about this."))}
            onRenaming={(old) => {
              setName({ old, next: old });
              setSheet("rename");
            }}
            onRenamed={(old, files) =>
              void run("rename", async () => {
                const { unsaved } = await documents.applyEdits(project, files, old);
                const count = files.length === 1 ? "1 file" : `${files.length} files`;
                setSaid(unsaved ? `Renamed in ${count}. Save the open ones to keep it.` : `Renamed in ${count}.`);
              })
            }
            onFormatted={(changed) => (changed ? undefined : setSaid("Already formatted."))}
            onSelected={(selection, what) => (what === "ask" ? onAsk?.(selection) : setInline({ selection }))}
            onRewritten={(wrong) => {
              if (wrong) return setInline((now) => now && { ...now, busy: false, problem: now.busy ? wrong : now.problem });
              setInline(undefined);
              setInstruction("");
            }}
            onTrouble={setProblem}
            onProblem={(error) => setBroken(error.message)}
          />
        </View>
      </>
    );
  };

  return (
    <View className="flex-1 bg-charcoal-bg">
      {header(controls)}
      {finding && source ? (
        <View className="flex-row items-center gap-1 px-3 pt-2 pb-1">
          <SearchField label="Find" autoFocus value={words} className="flex-1" onSubmitEditing={() => editor.current?.step("next")} onChangeText={(next) => { setWords(next); editor.current?.find(next); }} />
          {words ? <Text size="meta" tone="muted" className="px-1 tabular-nums">{found?.of ? `${found.at} of ${found.of}${found.more ? "+" : ""}` : "None"}</Text> : null}
          <IconButton label="Previous match" icon={ChevronUp} disabled={!found?.of} onPress={() => editor.current?.step("prev")} />
          <IconButton label="Next match" icon={ChevronDown} disabled={!found?.of} onPress={() => editor.current?.step("next")} />
          <IconButton label="Close" icon={X} onPress={stopFinding} />
        </View>
      ) : null}
      {document ? <HelpNotice project={project} help={help} computer={holder} /> : null}
      {review ? (
        <ReviewBar
          summary={review.text === null ? "An agent deleted this file" : review.base === null ? "An agent made this file" : `${review.changes} ${review.changes === 1 ? "change" : "changes"} by an agent`}
          busy={doing === "review"}
          onPrevious={review.base !== null && review.text !== null ? () => editor.current?.stepReview("prev") : undefined}
          onNext={review.base !== null && review.text !== null ? () => editor.current?.stepReview("next") : undefined}
          onUndo={undoEdits}
          onKeep={() => documents.keepAgentEdits(path)}
        />
      ) : null}
      {wrong ? <Notice tone="error" message={wrong} className="mx-3 mt-2" action={problem ? { label: "Dismiss", onPress: () => setProblem(undefined) } : { label: "Save again", onPress: () => void save() }} /> : null}
      {document?.overlaps ? <Notice tone="error" message={`This file changed on ${computer} in the same place as here.`} className="mx-3 mt-2" action={{ label: "Compare", onPress: () => setComparing(true) }} /> : null}
      {document?.disk === null ? <Notice tone="error" message={`This file was deleted on ${computer}. Saving makes it again.`} className="mx-3 mt-2" /> : null}
      {waits ? <Notice message={waits} className="mx-3 mt-2" /> : null}
      {document && unread && !waits ? <Notice tone="error" message={unread} className="mx-3 mt-2" action={{ label: "Try again", onPress: () => void read() }} /> : null}
      {said ? <Notice message={said} className="mx-3 mt-2" action={{ label: "OK", onPress: () => setSaid(undefined) }} /> : null}
      <KeyboardPage
        foot={
          inline ? (
            <InlineEditBox
              value={instruction}
              onChange={setInstruction}
              selection={linesOf(inline.selection)}
              source={viaModel ? (ai.inlineEditModel.split("/").pop() ?? "OpenRouter") : "Your agent"}
              problem={inline.problem}
              busy={inline.busy}
              onCancel={stopEditing}
              onSubmit={rewrite}
            />
          ) : editing && document ? (
            <CodeKeys editor={editor} held={held} onTap={(key) => hold(tapped(held, key))} />
          ) : undefined
        }
      >
        {body()}
      </KeyboardPage>

      <SaveConflict open={comparing} path={path} relative={relative} computer={holder} onClose={() => setComparing(false)} />
      <ActionSheet
        open={sheet === "more"}
        onClose={() => setSheet(undefined)}
        label="More"
        rows={[
          { label: "Word wrap", icon: WrapText, many: true, selected: wrap, onPress: toggleWordWrap },
          ...(rewrites
            ? [{ label: "Edit with AI", detail: viaModel ? "OpenRouter" : "My agent", icon: PenLine, onPress: () => (setSource(true), editor.current?.selected("rewrite")) }]
            : []),
          ...(onAsk ? [{ label: "Ask an agent about this", icon: MessageSquarePlus, onPress: () => (setSource(true), editor.current?.selected("ask")) }] : []),
          ...(helps
            ? [
                { label: "What is this?", icon: CircleHelp, onPress: () => editor.current?.act("describe") },
                { label: "Go to definition", icon: ArrowRight, onPress: () => editor.current?.act("definition") },
                { label: "Find references", icon: FileSearch, onPress: () => editor.current?.act("references") },
                { label: "Rename", icon: TextCursorInput, onPress: () => editor.current?.act("rename") },
                { label: "Format file", icon: WandSparkles, onPress: () => editor.current?.act("format") },
              ]
            : []),
        ]}
      />
      <ConfirmSheet
        open={sheet === "rename"}
        onClose={() => setSheet(undefined)}
        title={`Rename ${name.old}`}
        confirm="Rename"
        disabled={!name.next.trim() || name.next === name.old}
        onConfirm={() => editor.current?.rename(name.next.trim())}
      >
        {(submit) => <TextField label="New name" autoFocus autoCapitalize="none" autoCorrect={false} value={name.next} onChangeText={(next) => setName({ ...name, next })} onSubmitEditing={submit} />}
      </ConfirmSheet>
      <BottomSheet open={described !== undefined} onClose={() => setDescribed(undefined)} label="What this is">
        <View className="px-4 pb-2"><Markdown text={described ?? ""} /></View>
      </BottomSheet>
      <FoundPlaces
        project={project}
        title={places?.title}
        places={places?.list}
        onClose={() => setPlaces(undefined)}
        onOpen={(place) => {
          setPlaces(undefined);
          go(place);
        }}
      />
    </View>
  );
}
