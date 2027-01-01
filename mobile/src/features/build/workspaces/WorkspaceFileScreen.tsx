import { isMarkdownFile } from "@misty/core/files/fileKinds";
import {
  editBetween,
  folderOf,
  nameOf,
  type WorkspaceContents,
} from "@misty/core/files/workspaceFiles";
import { Refused } from "@misty/agent-kit/host/refused";
import {
  afterSheet,
  Button,
  ConfirmSheet,
  EditBar,
  EditBarGap,
  EmptyState,
  IconButton,
  KeyboardPage,
  Markdown,
  Notice,
  Press,
  SearchField,
  Text,
} from "@misty-ui/mobile";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { usePreventRemove, type NavigationAction } from "@react-navigation/native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  ChevronDown,
  ChevronUp,
  IndentDecrease,
  IndentIncrease,
  Pencil,
  Redo2,
  Search,
  Undo2,
  X,
} from "lucide-react-native";
import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { ScrollView, View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import { AskedPage, useWorkspace } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { BinaryFile } from "./BinaryFile";
import { CodeEditor, type CodeEditorHandle, type EditorState, type FoundState } from "./CodeEditor";
import { SaveConflict, type Version } from "./SaveConflict";

/** What code is full of and a phone's keyboard hides. */
const keys = ["(", "[", "{", '"', "'", "`", "<", ">", "/", "=", ";", ":", "_", "|", "&", "$"];

/** A file in a workspace, read from its computer. Its text can be changed and saved back there. */
export function WorkspaceFileScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "WorkspaceFile">) {
  const { workspaceId, path, line } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "workspace.files.read", { workspace: workspaceId, path });
  const [editing, setEditing] = useState(false);
  const [finding, setFinding] = useState(false);
  const [words, setWords] = useState("");
  /** Markdown opens as it reads, unless a line of it was asked for. */
  const [source, setSource] = useState(!isMarkdownFile(path) || line !== undefined);
  const [state, setState] = useState<EditorState>({ canUndo: false, canRedo: false });
  const [found, setFound] = useState<FoundState>();
  const [leaving, setLeaving] = useState<NavigationAction>();
  /** The text that couldn't be saved because the file changed on the computer. */
  const [conflict, setConflict] = useState<string>();
  const [broken, setBroken] = useState<string>();
  const { doing, problem, setProblem, run } = useDoing();
  const editor = useRef<CodeEditorHandle>(null);
  const contents = asked.answer;
  const reading = useRef(contents);
  const isText = contents?.kind === "text";
  /** What the editor's text is a change of. */
  const [base, setBase] = useState<Version>();
  /** What the editor says now. */
  const [written, setWritten] = useState("");
  const dirty = base !== undefined && written !== base.text;
  /** What was read before the last save, which must not come back into the editor. */
  const old = useRef<WorkspaceContents>(undefined);
  const [first, setFirst] = useState<WorkspaceContents>();
  if (isText && !first) {
    setFirst(contents);
    // There is nothing to read in a new one.
    if (!contents.text) {
      setSource(true);
      setEditing(true);
    }
  }

  useEffect(() => {
    reading.current = contents;
    if (contents?.kind !== "text" || contents === old.current) return;
    // What is being written stays. Saving it says that the file changed.
    if (base && (base.revision === contents.revision || dirty || doing)) return;
    const next = { text: contents.text ?? "", revision: contents.revision ?? "" };
    if (base) editor.current?.replace(next.text);
    setBase(next);
    setWritten(next.text);
  }, [base, contents, dirty, doing]);
  // Dragging a selection sideways must not also swipe the page away. The screen's edge still does.
  useLayoutEffect(
    () => navigation.setOptions({ fullScreenGestureEnabled: !editing && !source }),
    [editing, navigation, source],
  );
  usePreventRemove(dirty, ({ data }: { data: { action: NavigationAction } }) =>
    setLeaving(data.action),
  );

  const send = async (from: Version, text: string) => {
    const edits = editBetween(from.text, text);
    const { revision } = edits.length
      ? await askWorkspace(workspaceId, "workspace.files.save", {
          path,
          revision: from.revision,
          edits,
        })
      : from;
    old.current = reading.current;
    setBase({ text, revision });
  };
  const save = () =>
    run("save", async () => {
      if (!base || !editor.current) return;
      const text = await editor.current.read();
      try {
        await send(base, text);
      } catch (reason) {
        if (reason instanceof Refused && reason.code === "changed") setConflict(text);
        throw reason;
      }
    });
  const theirs = async () => {
    const now = await askApp(computer?.id ?? "", "workspace.files.read", {
      workspace: workspaceId,
      path,
    });
    if (now.kind !== "text" || now.truncated)
      throw new Error("This file isn't text that can be changed here anymore.");
    return { text: now.text ?? "", revision: now.revision ?? "" };
  };
  const stopFinding = () => {
    setFinding(false);
    setWords("");
    editor.current?.find("");
  };
  const canEdit = isText && !contents.truncated;

  return (
    <>
      <AskedPage
        title={nameOf(path)}
        line={folderOf(path) || where}
        onBack={navigation.goBack}
        label="Reading the file"
        computer={computer}
        asked={asked}
        problem={problem}
        actions={
          editing ? (
            <>
              <IconButton
                label="Undo"
                icon={Undo2}
                disabled={!state.canUndo}
                onPress={() => editor.current?.undo()}
              />
              <IconButton
                label="Redo"
                icon={Redo2}
                disabled={!state.canRedo}
                onPress={() => editor.current?.redo()}
              />
              <Button
                label={dirty ? "Save" : "Done"}
                variant="primary"
                busy={doing === "save"}
                className="mr-1 ml-1"
                onPress={() => {
                  if (dirty) return void save();
                  setProblem(undefined);
                  setEditing(false);
                }}
              />
            </>
          ) : isText ? (
            <>
              {source ? (
                <IconButton
                  label="Find in this file"
                  icon={Search}
                  active={finding}
                  onPress={() => (finding ? stopFinding() : setFinding(true))}
                />
              ) : null}
              {isMarkdownFile(path) ? (
                <Button
                  size="sm"
                  variant="quiet"
                  label={source ? "Read" : "Source"}
                  onPress={() => {
                    stopFinding();
                    setSource(!source);
                  }}
                />
              ) : null}
              {canEdit ? (
                <IconButton
                  label="Edit"
                  icon={Pencil}
                  onPress={() => {
                    setSource(true);
                    setEditing(true);
                  }}
                />
              ) : null}
            </>
          ) : undefined
        }
        over={
          finding && source ? (
            <View className="flex-row items-center gap-1 px-3 pt-2">
              <SearchField
                label="Find"
                autoFocus
                onChangeText={(words) => {
                  setWords(words);
                  editor.current?.find(words);
                }}
                value={words}
                className="flex-1"
                onSubmitEditing={() => editor.current?.step("next")}
              />
              {words ? (
                <Text size="meta" tone="muted" className="px-1 tabular-nums">
                  {found?.of ? `${found.at} of ${found.of}${found.more ? "+" : ""}` : "None"}
                </Text>
              ) : null}
              <IconButton
                label="Previous match"
                icon={ChevronUp}
                disabled={!found?.of}
                onPress={() => editor.current?.step("prev")}
              />
              <IconButton
                label="Next match"
                icon={ChevronDown}
                disabled={!found?.of}
                onPress={() => editor.current?.step("next")}
              />
              <IconButton label="Close" icon={X} onPress={stopFinding} />
            </View>
          ) : null
        }
      >
        {(now) => {
          if (now.kind !== "text")
            return (
              <BinaryFile path={path} contents={now} computer={computer?.name ?? "the computer"} />
            );
          if (broken) return <EmptyState title={broken} />;
          return (
            <KeyboardPage foot={editing ? <Keys editor={editor} /> : undefined}>
              {now.truncated ? (
                <Notice
                  message="Only the start of this file is shown, so it can't be changed here."
                  className="mx-3 mt-3"
                />
              ) : null}
              {source ? null : (
                <ScrollView className="flex-1" contentContainerClassName="px-4 pt-4 pb-12">
                  <Markdown text={now.text ?? ""} />
                </ScrollView>
              )}
              {/* It keeps what is written in it while the page is read. */}
              <View className={source ? "flex-1" : "hidden"}>
                {first ? (
                  <CodeEditor
                    ref={editor}
                    name={nameOf(path)}
                    text={first.text ?? ""}
                    line={line}
                    editing={editing}
                    onText={setWritten}
                    onState={setState}
                    onFound={setFound}
                    onAsked={(to) =>
                      to === "find" ? setFinding(true) : dirty && !doing ? void save() : undefined
                    }
                    onProblem={(error) => setBroken(error.message)}
                  />
                ) : null}
              </View>
            </KeyboardPage>
          );
        }}
      </AskedPage>
      <SaveConflict
        path={path}
        computer={computer?.name ?? "The computer"}
        mine={conflict}
        read={theirs}
        onClose={() => setConflict(undefined)}
        onTheirs={(version) => {
          editor.current?.replace(version.text);
          setBase(version);
          setWritten(version.text);
          setConflict(undefined);
          setProblem(undefined);
        }}
        onMine={async (version, mine) => {
          await send(version, mine);
          setConflict(undefined);
          setProblem(undefined);
        }}
      />
      <ConfirmSheet
        open={Boolean(leaving)}
        onClose={() => setLeaving(undefined)}
        title="Leave without saving?"
        body={`What you changed in ${nameOf(path)} will be lost.`}
        confirm="Discard changes"
        cancel="Keep editing"
        danger
        onConfirm={() => {
          if (base) setWritten(base.text);
          const action = leaving;
          if (action) afterSheet(() => navigation.dispatch(action));
        }}
      />
    </>
  );
}

/** What a phone's keyboard makes hard to type in code, over it. */
function Keys({ editor }: { editor: RefObject<CodeEditorHandle | null> }) {
  return (
    <View className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg pt-1">
      <EditBar label="Code keys">
        <IconButton
          label="Indent less"
          icon={IndentDecrease}
          onPress={() => editor.current?.indent(true)}
        />
        <IconButton
          label="Indent"
          icon={IndentIncrease}
          onPress={() => editor.current?.indent(false)}
        />
        <EditBarGap />
        {keys.map((key) => (
          <Press
            key={key}
            accessibilityLabel={`Type ${key}`}
            hitSlop={4}
            wash="rounded-lg bg-control-active"
            className="min-h-9 min-w-9 items-center justify-center rounded-lg"
            onPress={() => editor.current?.type(key)}
          >
            <Text mono>{key}</Text>
          </Press>
        ))}
      </EditBar>
    </View>
  );
}
