import { taskPrompt } from "@misty/work/tasks/task_prompt";
import type { SpaceTask, TaskComment, TaskRelationKind } from "@misty/work/tasks/task_types";
import {
  ActionSheet,
  afterSheet,
  Button,
  ButtonPair,
  ComposerContext,
  EmptyState,
  IconButton,
  KeyboardPage,
  MessageComposer,
  Notice,
  PageHeader,
  PaneLoading,
  Press,
  SuggestionRows,
  TaskDescription,
  Text,
  keyboardDismissMode,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Ban, CornerDownRight, CornerLeftUp, Ellipsis, Link2, ListTree, OctagonX, Play, Plus, Waypoints } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance, type TextInputInstance } from "react-native";
import { Face } from "@/chats/Face";
import { askedFor, withMention } from "@/chats/mention";
import { useFilePicks } from "@/files/DraftFiles";
import { reasonOf, useDoing } from "@/model/asked";
import { me, useChats } from "@/model/chat_store";
import { changeTask, useProject, useTaskDetail, useTasks } from "@/model/task_store";
import { useBack } from "@/shell/back";
import type { Pages } from "@/shell/pages";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { Activity } from "./detail/Activity";
import { Files, taskFilesDraft } from "./detail/Files";
import { AddLinkSheet, Links } from "./detail/Links";
import { Relations, relationTitles } from "./detail/Relations";
import { Rewriter, type Rewriting } from "./detail/Rewriter";
import { Subtasks } from "./detail/Subtasks";
import { TaskActions, type TaskStep } from "./TaskActions";
import { TaskChips } from "./TaskChips";
import { TaskPickSheet } from "./TaskPickSheet";

type Props = NativeStackScreenProps<Pages, "Task">;

/** One task: what it is, how it stands, its parts, and everything said and done about it. */
export function TaskScreen({ route, navigation }: Props) {
  const { id, spaceId } = route.params;
  const task = useTasks((state) => state.tasks.find((item) => item.id === id));
  const { detail, load } = useTaskDetail(id, spaceId);
  const [unread, setUnread] = useState<string>();
  const again = () => {
    setUnread(undefined);
    load().catch((reason) => setUnread(reasonOf(reason)));
  };
  useEffect(again, [load]);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {task ? (
        <Opened task={task} detail={detail} unread={unread} onRetry={again} navigation={navigation} />
      ) : (
        <>
          <PageHeader title="Task" onBack={navigation.goBack} />
          {detail ? <EmptyState title="This task is gone" /> : <PaneLoading label="Opening the task" problem={unread} onRetry={again} />}
        </>
      )}
    </View>
  );
}

function Opened({ task, detail, unread, onRetry, navigation }: { task: SpaceTask; unread?: string; onRetry: () => void; navigation: Props["navigation"] } & Pick<ReturnType<typeof useTaskDetail>, "detail">) {
  const project = useProject(task.project_id);
  const known = useTasks((state) => state.tasks);
  const { problem: refused, dismiss, act, setDraft } = useTasks();
  const text = useTasks((state) => state.drafts[task.id] ?? "");
  const people = useChats((state) => state.people);
  const members = useChats((state) => state.spaces.find((space) => space.id === task.space_id)?.memberIds) ?? [];
  const [step, setStep] = useState<TaskStep>();
  const [adding, setAdding] = useState<"menu" | "subtask" | "link" | "parent" | TaskRelationKind>();
  const [rewriting, setRewriting] = useState<Rewriting>();
  const [running, setRunning] = useState(false);
  const [editing, setEditing] = useState<{ comment: TaskComment; text: string }>();
  const { doing, problem, run } = useDoing();
  const picks = useFilePicks(taskFilesDraft(task.id));
  const scroller = useRef<ScrollViewInstance>(null);
  const input = useRef<TextInputInstance>(null);
  // Set when a comment is posted, so the page follows it down once it is drawn.
  const follows = useRef(false);

  const inside = people.filter((person) => members.includes(person.id) && !person.ownerId);
  const names = inside.map((person) => person.name);
  const parent = detail?.ancestors.at(-1);
  const subtasks = known.filter((item) => item.parent_task_id === task.id && !item.archived_at);

  const open = (id: string) => navigation.push("Task", { id, spaceId: task.space_id });
  const written = editing?.text ?? text;
  const write = (value: string) => (editing ? setEditing({ ...editing, text: value }) : setDraft(task.id, value));
  const asked = askedFor(written);
  const suggested = asked === undefined ? [] : inside.filter((person) => person.id !== me && person.name.toLowerCase().startsWith(asked)).slice(0, 4);
  const submit = () => {
    const said = written.trim();
    if (!said || doing === "comment") return;
    follows.current = !editing;
    void run("comment", () => act(task.id, (api) => (editing ? api.editComment(task.space_id, editing.comment.id, said) : api.comment(task.space_id, task.id, said)))).then((worked) => {
      if (!worked) return;
      if (editing) setEditing(undefined);
      else setDraft(task.id, "");
    });
  };
  const rewrite = (at: Rewriting["at"]) => setRewriting({ title: task.title, description: task.description, at });
  const save = () => {
    if (!rewriting) return;
    void run("save", () => useTasks.getState().change(task.id, { title: rewriting.title.trim() || task.title, description: rewriting.description.trim() })).then((worked) => {
      if (worked) setRewriting(undefined);
    });
  };
  useBack(Boolean(rewriting), save);
  const relate = (kind: TaskRelationKind) => ({ label: relationTitles[kind], icon: kind === "blocked_by" ? Ban : kind === "blocks" ? OctagonX : Waypoints, onPress: () => afterSheet(() => setAdding(kind)) });
  const wrong = problem ?? picks.problem ?? refused;
  const picking = adding === "parent" ? "Make it a subtask of" : adding === "blocks" || adding === "blocked_by" || adding === "related" ? relationTitles[adding] : undefined;

  return (
    <>
      <PageHeader title={task.key} line={project?.name} onBack={navigation.goBack} actions={rewriting ? undefined : <IconButton label="Task actions" icon={Ellipsis} onPress={() => setStep("menu")} />} />
      <KeyboardPage
        foot={
          rewriting ? (
            <ButtonPair className="px-3 pt-2">
              <Button size="lg" variant="quiet" label="Cancel" disabled={doing === "save"} onPress={() => setRewriting(undefined)} />
              <Button size="lg" variant="primary" label="Save" busy={doing === "save"} disabled={!rewriting.title.trim()} onPress={save} />
            </ButtonPair>
          ) : (
            <View className="pt-1.5">
              <SuggestionRows
                items={suggested.map((person) => ({ id: person.id, mark: <Face person={person} size="sm" presence />, label: person.name, line: person.line }))}
                onPick={(id) => {
                  const picked = inside.find((person) => person.id === id);
                  if (picked) write(withMention(written, picked.name));
                }}
              />
              <MessageComposer
                inputRef={input}
                value={written}
                onChangeText={write}
                prompt="Leave a comment"
                onSend={submit}
                sendLabel={editing ? "Save" : "Comment"}
                context={editing ? <ComposerContext label="Editing" text={editing.comment.body.replace(/\s+/g, " ")} onCancel={() => setEditing(undefined)} /> : undefined}
              />
            </View>
          )
        }
      >
        <ScrollView
          ref={scroller}
          className="flex-1"
          contentContainerClassName="pt-4 pb-6"
          keyboardDismissMode={keyboardDismissMode}
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={() => {
            if (follows.current) scroller.current?.scrollToEnd({ animated: true });
            follows.current = false;
          }}
        >
          {wrong ? <Notice tone="error" message={wrong} action={problem || picks.problem ? undefined : { label: "Dismiss", onPress: dismiss }} className="mx-3 mb-3" /> : null}
          {unread ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: onRetry }} className="mx-3 mb-3" /> : null}
          {parent ? (
            <Press accessibilityLabel={`Subtask of ${parent.title}`} hitSlop={9} wash="rounded-md bg-row-active" className="mx-3 mb-1 max-w-full self-start rounded-md px-1" onPress={() => open(parent.id)}>
              <Text oneLine size="meta" tone="muted">{`Subtask of ${parent.key} ${parent.title}`}</Text>
            </Press>
          ) : null}
          {rewriting ? (
            <Rewriter value={rewriting} onChange={setRewriting} />
          ) : (
            <>
              <Text size="title" tone="bright" weight="semibold" accessibilityRole="header" accessibilityHint="Edits the title" className="px-4" onPress={() => rewrite("title")}>
                {task.title}
              </Text>
              <View className="pt-3 pb-3"><TaskChips task={task} onOpen={setStep} /></View>
              <View className="px-4">
                {task.description ? (
                  <TaskDescription text={task.description} onChange={(description) => changeTask(task.id, { description })} onPress={() => rewrite("description")} />
                ) : (
                  <Text size="body" tone="muted" accessibilityRole="button" className="py-1" onPress={() => rewrite("description")}>Add description…</Text>
                )}
              </View>
              <View className="mx-4 mt-3 flex-row flex-wrap gap-2">
                <Button label="Run in Work" icon={Play} onPress={() => setRunning(true)} />
                <Button label="Add" icon={Plus} onPress={() => setAdding("menu")} />
              </View>
            </>
          )}
          <Subtasks task={task} subtasks={subtasks} adding={adding === "subtask"} onAdding={(on) => setAdding(on ? "subtask" : undefined)} onOpen={open} />
          {detail ? (
            <>
              <Relations detail={detail} onOpen={open} />
              <Links task={task} links={detail.links} />
              <Files task={task} attachments={detail.attachments} />
              <Activity
                detail={detail}
                names={names}
                editingId={editing?.comment.id}
                onEdit={(comment) => {
                  setEditing({ comment, text: comment.body });
                  input.current?.focus();
                }}
              />
            </>
          ) : unread ? null : (
            <PaneLoading label="Reading its activity" />
          )}
        </ScrollView>
      </KeyboardPage>
      <TaskActions task={task} step={step} fields={["project"]} onStep={setStep} onOpen={open} onGone={navigation.goBack} />
      <ActionSheet
        open={adding === "menu"}
        onClose={() => setAdding(undefined)}
        label="Add to the task"
        rows={[
          { label: "Subtask", icon: ListTree, onPress: () => afterSheet(() => setAdding("subtask")) },
          ...picks.rows,
          { label: "Link", icon: Link2, onPress: () => afterSheet(() => setAdding("link")) },
          relate("blocked_by"),
          relate("blocks"),
          relate("related"),
          task.parent_task_id
            ? { label: "Make it a task of its own", icon: CornerLeftUp, onPress: () => changeTask(task.id, { parent_task_id: "" }) }
            : { label: "Make it a subtask", icon: CornerDownRight, onPress: () => afterSheet(() => setAdding("parent")) },
        ]}
      />
      <TaskPickSheet
        title={picking}
        task={task}
        leaveOut={adding === "parent" ? subtasks.map((item) => item.id) : (detail?.relations.map((relation) => relation.task.id) ?? [])}
        onPick={(other) => {
          if (adding === "parent") changeTask(task.id, { parent_task_id: other.id });
          else if (adding && adding in relationTitles) void run("relate", () => act(task.id, (api) => api.addRelation(task.space_id, task.id, other.id, adding as TaskRelationKind)));
        }}
        onClose={() => setAdding(undefined)}
      />
      <AddLinkSheet task={task} open={adding === "link"} onClose={() => setAdding(undefined)} />
      <NewConversationSheet open={running} prompt={taskPrompt(task, project)} onClose={() => setRunning(false)} onStarted={(id) => navigation.navigate("Conversation", { id })} />
    </>
  );
}
