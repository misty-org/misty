import { taskPrompt } from "@misty/core/tasks/taskPrompt";
import type { SpaceTask, TaskComment, TaskRelationKind } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  afterSheet,
  Button,
  ButtonPair,
  ComposerContext,
  EmptyState,
  IconButton,
  KeyboardPage,
  Notice,
  PageHeader,
  PaneLoading,
  Press,
  TaskDescription,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Ban,
  ChevronDown,
  ChevronUp,
  CopyCheck,
  CornerDownRight,
  CornerLeftUp,
  Ellipsis,
  Link2,
  ListTree,
  OctagonX,
  Play,
  Plus,
  Type,
  Waypoints,
} from "lucide-react-native";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance, type TextInputInstance } from "react-native";
import { PersonSheet } from "@/features/spaces/chats/PersonSheet";
import { DraftFiles, useFilePicks } from "@/app/shell/DraftFiles";
import { useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useChats } from "@/state/chatStore";
import { changeTask, useTeam, useTaskDetail, useTasks } from "@/state/taskStore";
import { useBack } from "@/app/shell/back";
import { MessageBox } from "@/app/shell/MessageBox";
import type { Pages } from "@/app/shell/pages";
import { NewConversationSheet } from "@/features/build/NewConversationSheet";
import { Activity } from "./detail/Activity";
import { Files, taskFilesDraft } from "./detail/Files";
import { AddLinkSheet, Links } from "./detail/Links";
import { Relations, relationTitles } from "./detail/Relations";
import { Rewriter, type Rewriting } from "./detail/Rewriter";
import { Subtasks } from "./detail/Subtasks";
import { TaskActions, type TaskStep } from "./TaskActions";
import { TaskChips } from "./TaskChips";
import { TaskPickSheet } from "./TaskPickSheet";
import { useTaskWords } from "./writing/useTaskWords";
import { useWriting } from "./writing/useWriting";
import { useWrittenFiles } from "./writing/useWrittenFiles";
import { PeopleToMention, WritingBar } from "./writing/WritingBar";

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
        // Another task starts afresh, with nothing open or half written of the last one.
        <Opened
          key={task.id}
          task={task}
          detail={detail}
          unread={unread}
          onRetry={again}
          navigation={navigation}
        />
      ) : (
        <>
          <PageHeader title="Task" onBack={navigation.goBack} />
          {detail ? (
            <EmptyState title="This task is gone" />
          ) : (
            <PaneLoading label="Opening the task" problem={unread} onRetry={again} />
          )}
        </>
      )}
    </View>
  );
}

function Opened({
  task,
  detail,
  unread,
  onRetry,
  navigation,
}: {
  task: SpaceTask;
  unread?: string;
  onRetry: () => void;
  navigation: Props["navigation"];
} & Pick<ReturnType<typeof useTaskDetail>, "detail">) {
  const team = useTeam(task.team_id);
  const known = useTasks((state) => state.tasks);
  const refused = useTasks((state) => state.problem);
  const dismiss = useTasks((state) => state.dismiss);
  const act = useTasks((state) => state.act);
  const setDraft = useTasks((state) => state.setDraft);
  const text = useTasks((state) => state.drafts[task.id] ?? "");
  const people = useChats((state) => state.people);
  const members = useChats(
    (state) => state.spaces.find((space) => space.id === task.space_id)?.memberIds,
  );
  const order = useTasks((state) => state.order);
  const [step, setStep] = useState<TaskStep>();
  const [adding, setAdding] = useState<"menu" | "subtask" | "link" | "parent" | TaskRelationKind>();
  const [rewriting, setRewriting] = useState<Rewriting>();
  const [running, setRunning] = useState(false);
  const [editing, setEditing] = useState<{ comment: TaskComment; text: string }>();
  const { doing, problem, run } = useDoing();
  const picks = useFilePicks(taskFilesDraft(task.id), undefined, {
    spaceId: task.space_id,
    conversationId: "",
  });
  const scroller = useRef<ScrollViewInstance>(null);
  const input = useRef<TextInputInstance>(null);
  // Set when a comment is posted, so the page follows it down once it is drawn.
  const follows = useRef(false);

  const names = useMemo(
    () =>
      people
        .filter((person) => members?.includes(person.id) && !person.ownerId)
        .map((person) => person.name),
    [members, people],
  );
  const [personId, setPersonId] = useState<string>();
  const words = useTaskWords(task, names, setPersonId);
  const [tools, setTools] = useState(false);
  const at = order.indexOf(task.id);
  const beside = [
    known.find((item) => item.id === order[at - 1]),
    known.find((item) => item.id === order[at + 1]),
  ] as const;
  const parent = detail?.ancestors.at(-1);
  const subtasks = known.filter((item) => item.parent_task_id === task.id && !item.archived_at);

  const open = (id: string) => navigation.push("Task", { id, spaceId: task.space_id });
  const written = editing?.text ?? text;
  const write = (value: string) =>
    editing ? setEditing({ ...editing, text: value }) : setDraft(task.id, value);
  const comment = useWriting(written, write, input);
  const said = useWrittenFiles(task, "comment", comment);
  const descriptionInput = useRef<TextInputInstance>(null);
  const setDescription = (description: string) =>
    setRewriting((now) => now && { ...now, description });
  const description = useWriting(rewriting?.description ?? "", setDescription, descriptionInput);
  const drawn = useWrittenFiles(task, "description", description);
  const submit = () => {
    const body = written.trim();
    if (!body || said.waiting || doing === "comment") return;
    follows.current = !editing;
    void run("comment", () =>
      act(task.id, (api) =>
        editing
          ? api.editComment(task.space_id, editing.comment.id, body)
          : api.comment(task.space_id, task.id, body),
      ),
    ).then((worked) => {
      if (!worked) return;
      if (editing) setEditing(undefined);
      else setDraft(task.id, "");
    });
  };
  const tick = useCallback((next: string) => changeTask(task.id, { description: next }), [task.id]);
  const rewrite = (at: Rewriting["at"]) =>
    setRewriting({ title: task.title, description: task.description, at });
  const save = () => {
    if (!rewriting || drawn.waiting) return;
    void run("save", () =>
      useTasks
        .getState()
        .change(task.id, {
          title: rewriting.title.trim() || task.title,
          description: rewriting.description.trim(),
        }),
    ).then((worked) => {
      if (worked) setRewriting(undefined);
    });
  };
  useBack(Boolean(rewriting), save);
  const relate = (kind: TaskRelationKind) => ({
    label: relationTitles[kind],
    icon:
      kind === "blocked_by"
        ? Ban
        : kind === "blocks"
          ? OctagonX
          : kind === "duplicate"
            ? CopyCheck
            : Waypoints,
    onPress: () => afterSheet(() => setAdding(kind)),
  });
  const wrong = problem ?? picks.problem ?? refused;
  const picking =
    adding === "parent"
      ? "Make it a subtask of"
      : adding && adding in relationTitles
        ? relationTitles[adding as TaskRelationKind]
        : undefined;

  return (
    <>
      <PageHeader
        title={task.key}
        line={team?.name}
        onBack={navigation.goBack}
        actions={
          rewriting ? undefined : (
            <>
              {at >= 0 && order.length > 1 ? (
                <>
                  <IconButton
                    label="Previous task"
                    icon={ChevronUp}
                    disabled={!beside[0]}
                    onPress={() =>
                      beside[0] &&
                      navigation.setParams({ id: beside[0].id, spaceId: beside[0].space_id })
                    }
                  />
                  <IconButton
                    label="Next task"
                    icon={ChevronDown}
                    disabled={!beside[1]}
                    onPress={() =>
                      beside[1] &&
                      navigation.setParams({ id: beside[1].id, spaceId: beside[1].space_id })
                    }
                  />
                </>
              ) : null}
              <IconButton label="Task actions" icon={Ellipsis} onPress={() => setStep("menu")} />
            </>
          )
        }
      />
      <KeyboardPage
        reading
        foot={
          rewriting ? (
            <View className="border-t-[0.5px] border-charcoal-border pt-1">
              {rewriting.at === "description" ? (
                <>
                  <PeopleToMention writing={description} spaceId={task.space_id} />
                  {drawn.waiting ? (
                    <View className="px-3">
                      <DraftFiles draft={drawn.draft} />
                    </View>
                  ) : null}
                  <WritingBar
                    writing={description}
                    files={drawn.rows}
                    problem={drawn.problem}
                    onRetry={drawn.onRetry}
                  />
                </>
              ) : null}
              <ButtonPair className="px-3 pt-2">
                <Button
                  size="lg"
                  variant="quiet"
                  label="Cancel"
                  disabled={doing === "save"}
                  onPress={() => setRewriting(undefined)}
                />
                <Button
                  size="lg"
                  variant="primary"
                  label="Save"
                  busy={doing === "save"}
                  disabled={!rewriting.title.trim() || drawn.waiting}
                  onPress={save}
                />
              </ButtonPair>
            </View>
          ) : (
            <View className="pt-1.5">
              <PeopleToMention writing={comment} spaceId={task.space_id} />
              {said.waiting ? (
                <View className="px-3">
                  <DraftFiles draft={said.draft} />
                </View>
              ) : null}
              {tools || said.problem ? (
                <WritingBar
                  writing={comment}
                  files={said.rows}
                  problem={said.problem}
                  onRetry={said.onRetry}
                />
              ) : null}
              <MessageBox
                inputRef={input}
                value={written}
                onChangeText={comment.typed}
                onCaret={(end, start) => comment.selected(start, end)}
                held={said.waiting}
                leading={
                  <IconButton
                    label={tools ? "Hide formatting" : "Formatting"}
                    icon={Type}
                    active={tools}
                    onPress={() => setTools(!tools)}
                  />
                }
                prompt="Leave a comment"
                onSend={submit}
                sendLabel={editing ? "Save" : "Comment"}
                context={
                  editing ? (
                    <ComposerContext
                      label="Editing"
                      text={editing.comment.body.replace(/\s+/g, " ")}
                      onCancel={() => setEditing(undefined)}
                    />
                  ) : undefined
                }
              />
            </View>
          )
        }
      >
        <ScrollView
          ref={scroller}
          className="flex-1"
          contentContainerClassName="w-full max-w-3xl self-center pt-4 pb-6"
          keyboardDismissMode={keyboardDismissMode}
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={() => {
            if (follows.current) scroller.current?.scrollToEnd({ animated: true });
            follows.current = false;
          }}
        >
          {wrong ? (
            <Notice
              tone="error"
              message={wrong}
              action={problem || picks.problem ? undefined : { label: "Dismiss", onPress: dismiss }}
              className="mx-3 mb-3"
            />
          ) : null}
          {unread ? (
            <Notice
              tone="error"
              message={unread}
              action={{ label: "Try again", onPress: onRetry }}
              className="mx-3 mb-3"
            />
          ) : null}
          {parent ? (
            <Press
              accessibilityLabel={`Subtask of ${parent.title}`}
              hitSlop={9}
              wash="rounded-md bg-row-active"
              className="mx-3 mb-1 max-w-full self-start rounded-md px-1"
              onPress={() => open(parent.id)}
            >
              <Text
                oneLine
                size="meta"
                tone="muted"
              >{`Subtask of ${parent.key} ${parent.title}`}</Text>
            </Press>
          ) : null}
          {rewriting ? (
            <Rewriter
              value={rewriting}
              writing={description}
              input={descriptionInput}
              onChange={setRewriting}
              onAt={(at) => setRewriting((now) => (now && now.at !== at ? { ...now, at } : now))}
            />
          ) : (
            <>
              <Text
                size="title"
                tone="bright"
                weight="semibold"
                accessibilityRole="header"
                accessibilityHint="Edits the title"
                className="px-4"
                onPress={() => rewrite("title")}
              >
                {task.title}
              </Text>
              <View className="pt-3 pb-3">
                <TaskChips task={task} onOpen={setStep} />
              </View>
              <View className="px-4">
                {task.description ? (
                  <TaskDescription
                    {...words}
                    text={task.description}
                    onChange={tick}
                    onPress={() => rewrite("description")}
                  />
                ) : (
                  <Text
                    size="body"
                    tone="muted"
                    accessibilityRole="button"
                    className="py-1"
                    onPress={() => rewrite("description")}
                  >
                    Add description…
                  </Text>
                )}
              </View>
              <View className="mx-4 mt-3 flex-row flex-wrap gap-2">
                <Button label="Run in Work" icon={Play} onPress={() => setRunning(true)} />
                <Button label="Add" icon={Plus} onPress={() => setAdding("menu")} />
              </View>
            </>
          )}
          <Subtasks
            task={task}
            subtasks={subtasks}
            adding={adding === "subtask"}
            onAdding={(on) => setAdding(on ? "subtask" : undefined)}
            onOpen={open}
          />
          {detail ? (
            <>
              <Relations detail={detail} onOpen={open} />
              <Links task={task} links={detail.links} />
              <Files task={task} attachments={detail.attachments} />
              <Activity
                detail={detail}
                words={words}
                onPerson={setPersonId}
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
      <TaskActions
        task={task}
        step={step}
        fields={["team"]}
        onEdit={() => rewrite("description")}
        onStep={setStep}
        onOpen={open}
        onGone={navigation.goBack}
      />
      <ActionSheet
        open={adding === "menu"}
        onClose={() => setAdding(undefined)}
        label="Add to the task"
        rows={[
          {
            label: "Subtask",
            icon: ListTree,
            onPress: () => afterSheet(() => setAdding("subtask")),
          },
          ...picks.rows,
          { label: "Link", icon: Link2, onPress: () => afterSheet(() => setAdding("link")) },
          relate("blocked_by"),
          relate("blocks"),
          relate("related"),
          relate("duplicate"),
          task.parent_task_id
            ? {
                label: "Make it a task of its own",
                icon: CornerLeftUp,
                onPress: () => changeTask(task.id, { parent_task_id: "" }),
              }
            : {
                label: "Make it a subtask",
                icon: CornerDownRight,
                onPress: () => afterSheet(() => setAdding("parent")),
              },
        ]}
      />
      <TaskPickSheet
        title={picking}
        task={task}
        leaveOut={
          adding === "parent"
            ? subtasks.map((item) => item.id)
            : (detail?.relations.map((relation) => relation.task.id) ?? [])
        }
        onPick={(other) => {
          if (adding === "parent") changeTask(task.id, { parent_task_id: other.id });
          else if (adding && adding in relationTitles)
            void run("relate", () =>
              act(task.id, (api) =>
                api.addRelation(task.space_id, task.id, other.id, adding as TaskRelationKind),
              ),
            );
        }}
        onClose={() => setAdding(undefined)}
      />
      <AddLinkSheet task={task} open={adding === "link"} onClose={() => setAdding(undefined)} />
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
      <NewConversationSheet
        open={running}
        prompt={taskPrompt(task, team)}
        onClose={() => setRunning(false)}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
      />
    </>
  );
}
