import {
  changedDraft,
  draftedTask,
  templatedDraft,
  type TaskDraft,
} from "@misty/core/tasks/taskDraft";
import { filterTeam, filterSeed, viewSeed } from "@misty/core/tasks/taskDisplay";
import type { TaskChange } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  BottomSheet,
  Button,
  ButtonPair,
  EmptyState,
  Icon,
  Notice,
  PaneLoading,
  PropertyChip,
  RowGroup,
  SwitchRow,
  Text,
  useThemeColor,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { LayoutTemplate } from "lucide-react-native";
import { useRef, useState } from "react";
import { TextInput, View, type TextInputInstance } from "react-native";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useSpaces } from "@/state/spaceStore";
import {
  isActive,
  isWholeSpace,
  useSetup,
  useSpaceTeams,
  useTasks,
  useTaskView,
} from "@/state/taskStore";
import type { PagesNavigation } from "@/app/shell/pages";
import { TaskChips } from "./TaskChips";
import { WritingField } from "./detail/Rewriter";
import { TaskFieldSheet, type TaskField } from "./TaskFieldSheet";
import { useWriting } from "./writing/useWriting";
import { PeopleToMention, WritingBar } from "./writing/WritingBar";

/** Writes a new task. It starts where the list is: in the open team, and as the open view and its filter hold it. */
export function NewTaskSheet(props: {
  open: boolean;
  /** What it starts with, such as the column it was added under. */ start?: Partial<TaskDraft>;
  onClose: () => void;
}) {
  if (!props.open) return null;
  return <OpenNewTaskSheet {...props} />;
}

function OpenNewTaskSheet({
  open,
  start: from,
  onClose,
}: {
  open: boolean;
  start?: Partial<TaskDraft>;
  onClose: () => void;
}) {
  const navigation = useNavigation<PagesNavigation>();
  const { scope, view, filter } = useTaskView();
  const labels = useTasks((state) => state.labels);
  const records = useSpaces((state) => state.records);
  const teams = useSpaceTeams().filter(isActive);
  const projects = useTasks((state) => state.projects);
  const read = useTasks((state) => state.ready);
  const unread = useTasks((state) => state.problem);
  const load = useTasks((state) => state.load);
  const [field, setField] = useState<TaskField>();
  const [templating, setTemplating] = useState(false);
  const [templateId, setTemplateId] = useState<string>();
  const [another, setAnother] = useState(false);
  /** The description is being written, so its tools are over the keyboard. */
  const [writing, setWriting] = useState(false);
  const { doing, problem, run } = useDoing();
  const here = teams.find(
    (team) => team.id === (isWholeSpace(scope) ? filterTeam(filter) : scope),
  )?.id;
  const seedIn = (teamId: string) => {
    const spaceId = teams.find((team) => team.id === teamId)?.space_id ?? "";
    const isMember = (id: string) =>
      Boolean(records?.[spaceId]?.members.some((member) => member.user_id === id));
    return {
      ...viewSeed(view.id, me),
      ...filterSeed(filter, spaceId, labels, isMember),
    } as Partial<TaskDraft>;
  };
  const blank = (teamId: string): TaskDraft => ({
    team_id: teamId,
    title: "",
    description: "",
    status: "todo",
    priority: "none",
    label_ids: [],
    fields: {},
    ...seedIn(teamId),
  });
  const [draft, setDraft] = useState(() => blank(here ?? teams[0]?.id ?? ""));
  const setup = useSetup(draft.team_id);
  const templates = setup?.templates ?? [];
  const template = templates.find((item) => item.id === templateId);
  const start = (teamId: string) => {
    setDraft(blank(teamId));
    setTemplateId(undefined);
  };
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    // What was typed before it was closed is still there. An empty one starts again from the list.
    if (open) {
      const teamId =
        from?.team_id ??
        here ??
        (teams.some((item) => item.id === draft.team_id) ? draft.team_id : (teams[0]?.id ?? ""));
      const words = { title: draft.title, description: draft.description };
      const written = Boolean(words.title.trim() || words.description.trim());
      if (!written) start(teamId);
      // Another Space is open by now, and only the words go along.
      else if (!teams.some((item) => item.id === draft.team_id))
        setDraft({ ...blank(teamId), ...words });
      // Added somewhere else, so what was typed goes there.
      if (from)
        setDraft({
          ...(written && teamId === draft.team_id
            ? draft
            : { ...blank(teamId), ...(written ? words : {}) }),
          ...from,
        });
      setWriting(false);
    }
  }
  const description = useRef<TextInputInstance>(null);
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");

  const change = (next: TaskChange) => setDraft((now) => changedDraft(now, next, setup));
  const words = useWriting(
    draft.description,
    (value) => change({ description: value }),
    description,
  );
  const team = teams.find((item) => item.id === draft.team_id);
  const moveTo = (id: string) => {
    setTemplateId(undefined);
    // Columns, fields, cycles and sizes are a team's own, so those don't come along.
    setDraft((now) => ({
      ...now,
      team_id: id,
      column_id: undefined,
      cycle_id: undefined,
      estimate: undefined,
      fields: {},
      ...(projects.some((project) => project.id === now.project_id && project.team_ids.includes(id))
        ? {}
        : { project_id: undefined, milestone_id: undefined }),
    }));
  };
  const ready = Boolean(draft.title.trim() && team);
  const create = () => {
    if (!ready || !team || doing) return;
    void run("create", () =>
      useTasks.getState().create(team.space_id, draftedTask(draft, setup)),
    ).then((worked) => {
      if (!worked) return;
      if (another)
        return setDraft((now) => ({
          ...now,
          title: template?.title ?? "",
          description: template?.description ?? "",
        }));
      start(team.id);
      onClose();
    });
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      label="New task"
      footer={
        <>
          {writing && team ? (
            <View className="border-t-[0.5px] border-charcoal-border pt-1">
              <PeopleToMention writing={words} spaceId={team.space_id} />
              <WritingBar writing={words} />
            </View>
          ) : null}
          <ButtonPair className="px-3 pt-2">
            <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
            <Button
              size="lg"
              variant="primary"
              label="Create task"
              busy={Boolean(doing)}
              disabled={!ready}
              onPress={create}
            />
          </ButtonPair>
        </>
      }
    >
      {teams.length ? (
        <>
          <TextInput
            autoFocus
            value={draft.title}
            onChangeText={(title) => change({ title })}
            placeholder="Task title"
            accessibilityLabel="Task title"
            placeholderTextColor={muted}
            selectionColor={bright}
            maxLength={240}
            returnKeyType="done"
            onSubmitEditing={create}
            onFocus={() => setWriting(false)}
            className="mx-4 min-h-10 py-1 font-sans text-[20px] font-semibold text-cream-bright"
          />
          <WritingField
            writing={words}
            input={description}
            label="Description"
            prompt="Add description…"
            onFocus={() => setWriting(true)}
            className="mx-4 mb-3 min-h-20 py-1"
          />
          {templates.length ? (
            <View className="flex-row px-4 pb-1.5">
              <PropertyChip
                label="Template"
                value={template?.name ?? "Template"}
                empty={!template}
                mark={<Icon icon={LayoutTemplate} size="detail" color="cream-muted" />}
                onPress={() => setTemplating(true)}
              />
            </View>
          ) : null}
          <TaskChips task={draft} onOpen={setField} />
          <View className="pt-3">
            <RowGroup>
              <SwitchRow label="Create another" on={another} onChange={setAnother} />
            </RowGroup>
          </View>
          {problem ? <Notice tone="error" message={problem} className="mx-3 mt-3" /> : null}
        </>
      ) : !read ? (
        <View className="h-40">
          <PaneLoading label="Reading your teams" problem={unread} onRetry={() => void load()} />
        </View>
      ) : (
        <View>
          <EmptyState
            title="No teams yet"
            action={{
              label: "New team",
              onPress: () => {
                onClose();
                navigation.navigate("NewTeam");
              },
            }}
          />
          <Text tone="muted" className="px-6 text-center">
            A task belongs to a team.
          </Text>
        </View>
      )}
      <TaskFieldSheet
        field={field}
        task={draft}
        onChange={change}
        onMove={moveTo}
        onClose={() => setField(undefined)}
      />
      <ActionSheet
        open={templating}
        onClose={() => setTemplating(false)}
        label="Template"
        rows={[undefined, ...templates].map((item) => ({
          label: item?.name ?? "No template",
          selected: item?.id === templateId,
          onPress: () => {
            setTemplateId(item?.id);
            setDraft((now) => templatedDraft(now, item));
          },
        }))}
      />
    </BottomSheet>
  );
}
