import { changedDraft, draftedTask, templatedDraft, type TaskDraft } from "@misty/work/tasks/task_draft";
import type { TaskChange } from "@misty/work/tasks/task_types";
import { ActionSheet, BottomSheet, Button, ButtonPair, EmptyState, Icon, Notice, PaneLoading, PropertyChip, RowGroup, SwitchRow, Text, useThemeColor } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { LayoutTemplate } from "lucide-react-native";
import { useRef, useState } from "react";
import { TextInput, View, type TextInputInstance } from "react-native";
import { useDoing } from "@/model/asked";
import { me } from "@/model/chat_store";
import { isActive, useSetup, useTasks } from "@/model/task_store";
import type { PagesNavigation } from "@/shell/pages";
import { TaskChips } from "./TaskChips";
import { WritingField } from "./detail/Rewriter";
import { TaskFieldSheet, type TaskField } from "./TaskFieldSheet";
import { useWriting } from "./writing/use_writing";
import { PeopleToMention, WritingBar } from "./writing/WritingBar";

/** Writes a new task. It starts where the list is: in the open project, or on the person's own list. */
export function NewTaskSheet({ open, start: from, onClose }: { open: boolean; /** What it starts with, such as the column it was added under. */ start?: Partial<TaskDraft>; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const all = useTasks((state) => state.projects);
  const scope = useTasks((state) => state.scope);
  const projects = all.filter(isActive);
  const { ready: read, problem: unread, load } = useTasks();
  const [field, setField] = useState<TaskField>();
  const [templating, setTemplating] = useState(false);
  const [templateId, setTemplateId] = useState<string>();
  const [another, setAnother] = useState(false);
  /** The description is being written, so its tools are over the keyboard. */
  const [writing, setWriting] = useState(false);
  const { doing, problem, run } = useDoing();
  const here = projects.find((project) => project.id === scope)?.id;
  const blank = (projectId: string): TaskDraft => ({ project_id: projectId, title: "", description: "", status: "todo", priority: "none", assignee_user_id: scope === "mine" ? me : undefined, label_ids: [], fields: {} });
  const [draft, setDraft] = useState(() => blank(here ?? projects[0]?.id ?? ""));
  const setup = useSetup(draft.project_id);
  const templates = setup?.templates ?? [];
  const template = templates.find((item) => item.id === templateId);
  const start = (projectId: string) => {
    setDraft(blank(projectId));
    setTemplateId(undefined);
  };
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    // What was typed before it was closed is still there. An empty one starts again from the list.
    if (open) {
      const projectId = from?.project_id ?? here ?? (draft.project_id || projects[0]?.id || "");
      const words = { title: draft.title, description: draft.description };
      const written = Boolean(words.title.trim() || words.description.trim());
      if (!written) start(projectId);
      // Added somewhere else, so what was typed goes there.
      if (from) setDraft({ ...(written && projectId === draft.project_id ? draft : { ...blank(projectId), ...(written ? words : {}) }), ...from });
      setWriting(false);
    }
  }
  const description = useRef<TextInputInstance>(null);
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");

  const change = (next: TaskChange) => setDraft((now) => changedDraft(now, next, setup));
  const words = useWriting(draft.description, (value) => change({ description: value }), description);
  const project = projects.find((item) => item.id === draft.project_id);
  const moveTo = (id: string) => {
    const left = projects.find((item) => item.id === id)?.space_id !== project?.space_id;
    setTemplateId(undefined);
    // Columns and fields are a project's own, and people and labels a Space's, so those don't come along.
    setDraft((now) => ({ ...now, project_id: id, column_id: undefined, fields: {}, ...(left ? { label_ids: [], assignee_user_id: now.assignee_user_id === me ? me : undefined } : {}) }));
  };
  const ready = Boolean(draft.title.trim() && project);
  const create = () => {
    if (!ready || !project || doing) return;
    void run("create", () => useTasks.getState().create(project.space_id, draftedTask(draft, setup))).then((worked) => {
      if (!worked) return;
      if (another) return setDraft((now) => ({ ...now, title: template?.title ?? "", description: template?.description ?? "" }));
      start(project.id);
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
          {writing && project ? (
            <View className="border-t-[0.5px] border-charcoal-border pt-1">
              <PeopleToMention writing={words} spaceId={project.space_id} />
              <WritingBar writing={words} />
            </View>
          ) : null}
          <ButtonPair className="px-3 pt-2">
            <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
            <Button size="lg" variant="primary" label="Create task" busy={Boolean(doing)} disabled={!ready} onPress={create} />
          </ButtonPair>
        </>
      }
    >
      {projects.length ? (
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
          <WritingField writing={words} input={description} label="Description" prompt="Add description…" onFocus={() => setWriting(true)} className="mx-4 mb-3 min-h-20 py-1" />
          {templates.length ? (
            <View className="flex-row px-4 pb-1.5">
              <PropertyChip label="Template" value={template?.name ?? "Template"} empty={!template} mark={<Icon icon={LayoutTemplate} size="detail" color="cream-muted" />} onPress={() => setTemplating(true)} />
            </View>
          ) : null}
          <TaskChips task={draft} onOpen={setField} />
          <View className="pt-3"><RowGroup><SwitchRow label="Create another" on={another} onChange={setAnother} /></RowGroup></View>
          {problem ? <Notice tone="error" message={problem} className="mx-3 mt-3" /> : null}
        </>
      ) : !read ? (
        <View className="h-40"><PaneLoading label="Reading your projects" problem={unread} onRetry={() => void load()} /></View>
      ) : (
        <View>
          <EmptyState
            title="No projects yet"
            action={{
              label: "New project",
              onPress: () => {
                onClose();
                navigation.navigate("NewProject");
              },
            }}
          />
          <Text tone="muted" className="px-6 text-center">A task belongs to a project.</Text>
        </View>
      )}
      <TaskFieldSheet field={field} task={draft} onChange={change} onMove={moveTo} onClose={() => setField(undefined)} />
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
