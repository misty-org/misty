import {
  afterSheet,
  ActionSheet,
  ActivityComment,
  ActivityLine,
  Button,
  ComposerContext,
  EmptyState,
  Icon,
  IconButton,
  KeyboardPage,
  MessageComposer,
  MessageText,
  PageHeader,
  Press,
  SectionHeading,
  SuggestionRows,
  TaskDescription,
  Text,
  useThemeColor,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { Copy, Ellipsis, Pencil, Play, Plus, Trash2 } from "lucide-react-native";
import { useMemo, useRef, useState } from "react";
import { ScrollView, TextInput, View, type ScrollViewInstance, type TextInputInstance } from "react-native";
import { Face } from "@/chats/Face";
import { PersonSheet } from "@/chats/PersonSheet";
import { askedFor, withMention } from "@/chats/mention";
import { shortTime } from "@/chats/time";
import { me, useChats } from "@/model/chat_store";
import { taskKey, taskPrompt, useTasks } from "@/model/task_store";
import type { Task, TaskComment } from "@/model/task_types";
import type { Pages } from "@/shell/pages";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { ActivityMark } from "./ActivityMark";
import { TaskChips } from "./TaskChips";
import { TaskFieldSheet, type TaskField } from "./TaskFieldSheet";
import { TaskItem } from "./TaskItem";

type Props = NativeStackScreenProps<Pages, "Task">;

/** One task: what it is, how it stands, its parts, and everything said and done about it. */
export function TaskScreen({ route, navigation }: Props) {
  const task = useTasks((state) => state.tasks.find((item) => item.id === route.params.id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      {task ? (
        <Opened task={task} navigation={navigation} />
      ) : (
        <>
          <PageHeader title="Task" onBack={navigation.goBack} />
          <EmptyState title="This task is gone" />
        </>
      )}
    </View>
  );
}

function Opened({ task, navigation }: { task: Task; navigation: Props["navigation"] }) {
  const { projects, tasks, relations, update, comment, editComment } = useTasks();
  const people = useChats((state) => state.people);
  const spaces = useChats((state) => state.spaces);
  const [field, setField] = useState<TaskField | "menu">();
  const [rewriting, setRewriting] = useState<{ title: string; description: string; at: "title" | "description" }>();
  const [running, setRunning] = useState(false);
  const [text, setText] = useState("");
  const [editing, setEditing] = useState<{ comment: TaskComment; text: string }>();
  const scroller = useRef<ScrollViewInstance>(null);
  const input = useRef<TextInputInstance>(null);
  // Set when a comment is posted, so the page follows it down once it is drawn.
  const follows = useRef(false);

  const parent = tasks.find((item) => item.id === task.parentId);
  const subtasks = tasks.filter((item) => item.parentId === task.id && !item.archived);
  const linked = (title: string, ids: string[]) => ({ title, tasks: tasks.filter((item) => ids.includes(item.id)) });
  const links = [
    linked("Blocked by", relations.filter((item) => item.kind === "blocks" && item.toId === task.id).map((item) => item.fromId)),
    linked("Blocks", relations.filter((item) => item.kind === "blocks" && item.fromId === task.id).map((item) => item.toId)),
    linked("Related", relations.flatMap((item) => (item.kind !== "related" ? [] : item.fromId === task.id ? [item.toId] : item.toId === task.id ? [item.fromId] : []))),
  ].filter((group) => group.tasks.length);

  const spaceId = projects.find((project) => project.id === task.projectId)?.spaceId;
  const members = spaces.find((space) => space.id === spaceId)?.memberIds ?? [];
  const inside = people.filter((person) => members.includes(person.id) && !person.ownerId);
  const names = inside.map((person) => person.name);

  const open = (id: string) => navigation.push("Task", { id });
  const written = editing?.text ?? text;
  const write = (value: string) => (editing ? setEditing({ ...editing, text: value }) : setText(value));
  const asked = askedFor(written);
  const suggested = asked === undefined ? [] : inside.filter((person) => person.id !== me && person.name.toLowerCase().startsWith(asked)).slice(0, 4);
  const submit = () => {
    if (editing) {
      editComment(editing.comment.id, editing.text.trim());
      setEditing(undefined);
      return;
    }
    follows.current = true;
    comment(task.id, text.trim());
    setText("");
  };
  const rewrite = (at: "title" | "description") => setRewriting({ title: task.title, description: task.description, at });

  return (
    <>
      <PageHeader
        title={taskKey(task, projects)}
        onBack={navigation.goBack}
        actions={rewriting ? undefined : <IconButton label="Task actions" icon={Ellipsis} onPress={() => setField("menu")} />}
      />
      <KeyboardPage
        foot={
          rewriting ? (
            <View className="flex-row gap-2 px-3 pt-2">
              <Button size="lg" variant="quiet" label="Cancel" className="flex-1" onPress={() => setRewriting(undefined)} />
              <Button
                size="lg"
                variant="primary"
                label="Save"
                className="flex-1"
                disabled={!rewriting.title.trim()}
                onPress={() => {
                  update(task.id, { title: rewriting.title.trim(), description: rewriting.description.trim() });
                  setRewriting(undefined);
                }}
              />
            </View>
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
                context={
                  editing ? (
                    <ComposerContext label="Editing" text={editing.comment.text.replace(/\s+/g, " ")} onCancel={() => setEditing(undefined)} />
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
          contentContainerClassName="pt-4 pb-6"
          keyboardDismissMode="interactive"
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={() => {
            if (follows.current) scroller.current?.scrollToEnd({ animated: true });
            follows.current = false;
          }}
        >
          {parent ? (
            <Press
              accessibilityLabel={`Subtask of ${parent.title}`}
              hitSlop={9}
              wash="rounded-md bg-row-active"
              className="mx-3 mb-1 max-w-full self-start rounded-md px-1"
              onPress={() => open(parent.id)}
            >
              <Text oneLine size="meta" tone="muted">{`Subtask of ${taskKey(parent, projects)} ${parent.title}`}</Text>
            </Press>
          ) : null}
          {rewriting ? (
            <Rewriter value={rewriting} onChange={setRewriting} />
          ) : (
            <>
              <Text size="title" tone="bright" weight="semibold" accessibilityRole="header" accessibilityHint="Edits the title" className="px-4" onPress={() => rewrite("title")}>
                {task.title}
              </Text>
              <View className="pt-3 pb-3"><TaskChips task={task} onOpen={setField} /></View>
              <View className="px-4">
                {task.description ? (
                  <TaskDescription text={task.description} onChange={(description) => update(task.id, { description })} onPress={() => rewrite("description")} />
                ) : (
                  <Text size="body" tone="muted" accessibilityRole="button" className="py-1" onPress={() => rewrite("description")}>Add description…</Text>
                )}
              </View>
              <Button label="Run in Work" icon={Play} className="mx-4 mt-3 self-start" onPress={() => setRunning(true)} />
            </>
          )}
          <Subtasks task={task} subtasks={subtasks} onOpen={open} />
          {links.map((group) => (
            <View key={group.title} className="pt-2">
              <SectionHeading title={group.title} />
              {group.tasks.map((item) => <TaskItem key={item.id} task={item} onPress={() => open(item.id)} />)}
            </View>
          ))}
          <Activity
            taskId={task.id}
            names={names}
            editingId={editing?.comment.id}
            onEdit={(item) => {
              setEditing({ comment: item, text: item.text });
              input.current?.focus();
            }}
          />
        </ScrollView>
      </KeyboardPage>
      <TaskFieldSheet
        field={field}
        task={task}
        menu={["start", "project"]}
        onChange={(change) => {
          update(task.id, change);
          if (change.archived) navigation.goBack();
        }}
        onClose={() => setField(undefined)}
      />
      <NewConversationSheet
        open={running}
        prompt={taskPrompt(task, projects)}
        onClose={() => setRunning(false)}
        onStarted={(id) => navigation.navigate("Conversation", { id })}
      />
    </>
  );
}

type Rewriting = { title: string; description: string; at: "title" | "description" };

/** The title and description as fields, saved together from the foot of the page. */
function Rewriter({ value, onChange }: { value: Rewriting; onChange: (value: Rewriting) => void }) {
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  return (
    <View className="px-4 pb-2">
      <TextInput
        multiline
        submitBehavior="blurAndSubmit"
        scrollEnabled={false}
        autoFocus={value.at === "title"}
        value={value.title}
        onChangeText={(title) => onChange({ ...value, title })}
        placeholder="Task title"
        accessibilityLabel="Task title"
        placeholderTextColor={muted}
        selectionColor={bright}
        maxLength={240}
        className="font-sans text-[20px] font-semibold text-cream-bright"
      />
      <TextInput
        multiline
        scrollEnabled={false}
        autoFocus={value.at === "description"}
        value={value.description}
        onChangeText={(description) => onChange({ ...value, description })}
        placeholder="Add description…"
        accessibilityLabel="Description"
        placeholderTextColor={muted}
        selectionColor={bright}
        className="mt-3 min-h-24 font-sans text-[16px] text-cream"
      />
    </View>
  );
}

function Subtasks({ task, subtasks, onOpen }: { task: Task; subtasks: Task[]; onOpen: (id: string) => void }) {
  const add = useTasks((state) => state.add);
  const update = useTasks((state) => state.update);
  const [draft, setDraft] = useState<string>();
  const [changingId, setChangingId] = useState<string>();
  const [changing, setChanging] = useState(false);
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  const changed = subtasks.find((item) => item.id === changingId);
  const create = () => {
    const title = draft?.trim();
    if (!title) return setDraft(undefined);
    add({ projectId: task.projectId, status: "todo", priority: "none", labelIds: [], title, parentId: task.id });
    // Ready for the next one.
    setDraft("");
  };
  return (
    <View className="pt-2">
      {subtasks.length ? <SectionHeading title="Subtasks" count={subtasks.length} /> : null}
      {[...subtasks].sort((a, b) => a.number - b.number).map((item) => (
        <TaskItem
          key={item.id}
          task={item}
          onPress={() => onOpen(item.id)}
          onStatus={() => {
            setChangingId(item.id);
            setChanging(true);
          }}
        />
      ))}
      {draft === undefined ? (
        <Press accessibilityLabel="Add subtask" wash="bg-row-active" className="min-h-10 flex-row items-center gap-3 px-4" onPress={() => setDraft("")}>
          <Icon icon={Plus} color="cream-muted" />
          <Text tone="muted">Add subtask</Text>
        </Press>
      ) : (
        <View className="min-h-10 flex-row items-center gap-3 px-4">
          <Icon icon={Plus} color="cream-muted" />
          <TextInput
            autoFocus
            value={draft}
            onChangeText={setDraft}
            placeholder="Subtask title"
            accessibilityLabel="Subtask title"
            placeholderTextColor={muted}
            selectionColor={bright}
            maxLength={240}
            returnKeyType="next"
            submitBehavior="submit"
            onSubmitEditing={create}
            onBlur={() => {
              create();
              setDraft(undefined);
            }}
            className="min-w-0 flex-1 py-2 font-sans text-[16px] text-cream"
          />
        </View>
      )}
      {changed ? (
        <TaskFieldSheet field={changing ? "status" : undefined} task={changed} onChange={(change) => update(changed.id, change)} onClose={() => setChanging(false)} />
      ) : null}
    </View>
  );
}

/** What was done to the task and said about it, oldest first. */
function Activity({ taskId, names, editingId, onEdit }: { taskId: string; names: string[]; editingId?: string; onEdit: (comment: TaskComment) => void }) {
  const { events, comments, removeComment } = useTasks();
  const people = useChats((state) => state.people);
  const [held, setHeld] = useState<{ comment: TaskComment; open: boolean }>();
  const [personId, setPersonId] = useState<string>();
  const items = useMemo(
    () =>
      [
        ...events.filter((item) => item.taskId === taskId).map((event) => ({ id: event.id, at: event.at, event, comment: undefined })),
        ...comments.filter((item) => item.taskId === taskId).map((comment) => ({ id: comment.id, at: comment.at, event: undefined, comment })),
      ].sort((a, b) => a.at - b.at),
    [comments, events, taskId],
  );
  if (!items.length) return null;
  return (
    <View className="pt-2">
      <SectionHeading title="Activity" />
      {items.map(({ id, at, event, comment }) => {
        const person = people.find((item) => item.id === (event?.actorId ?? comment?.authorId));
        if (!person) return null;
        if (event) return <ActivityLine key={id} mark={<ActivityMark part={event} />} name={person.name} text={event.text} when={shortTime(at)} />;
        if (!comment) return null;
        return (
          <ActivityComment
            key={id}
            face={<Face person={person} size="xs" />}
            name={person.name}
            when={shortTime(at)}
            spoken={`${person.name}, ${shortTime(at)}. ${comment.text.replace(/[`*]/g, "")}${comment.edited ? ", edited" : ""}`}
            active={id === editingId}
            onOpenPerson={() => setPersonId(person.id)}
            onLongPress={() => setHeld({ comment, open: true })}
            accessibilityActions={[{ name: "more", label: "Comment actions" }]}
            onAccessibilityAction={() => setHeld({ comment, open: true })}
          >
            <MessageText
              text={comment.text}
              mentions={names}
              edited={comment.edited}
              onMention={(name) => setPersonId(people.find((item) => item.name === name)?.id)}
            />
          </ActivityComment>
        );
      })}
      <ActionSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        label="Comment actions"
        rows={
          held
            ? [
                // The message box can't take focus until the sheet over it is gone.
                ...(held.comment.authorId === me ? [{ label: "Edit", icon: Pencil, onPress: () => afterSheet(() => onEdit(held.comment)) }] : []),
                { label: "Copy", icon: Copy, onPress: () => void Clipboard.setStringAsync(held.comment.text) },
                ...(held.comment.authorId === me ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => removeComment(held.comment.id) }] : []),
              ]
            : []
        }
      />
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </View>
  );
}
