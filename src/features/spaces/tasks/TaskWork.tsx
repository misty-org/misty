import { Link2, Plus } from "lucide-react";
import { InlineLink, ListRow, Button, SidewaysScroll, Surface, Text, notify } from "@misty/ui";
import { openAgentThreadPort } from "@/features/spaces/overview/section_ports";
import { tasksAPI } from "./tasks_api";
import { assigneeName, PersonOrAgentFace } from "./TaskFace";
import { TaskArtifacts } from "./TaskArtifacts";
import { TaskConversation } from "./TaskConversation";
import { TaskProperties } from "./TaskProperties";
import { TaskFiles, TaskRelations, TaskSubtasks } from "./TaskSections";
import { AddLinkDialog, TaskLinks } from "./TaskLinks";
import { TaskDescription, TaskTitleField } from "./TaskWriting";
import { uploadTaskFiles } from "./task_files";
import type { SpaceTask, TaskChange, TaskDetail, TaskRelationKind } from "./task_types";
import type { TaskViewProps } from "./TaskPanel";

export function TaskWork({
  props,
  detail,
  current,
  layout,
  title,
  picker,
  setPicker,
  addingLink,
  setAddingLink,
  addingSubtask,
  setAddingSubtask,
  load,
}: {
  props: TaskViewProps;
  detail: TaskDetail;
  current: SpaceTask;
  layout: "panel" | "page";
  title: React.RefObject<HTMLTextAreaElement | null>;
  picker: TaskRelationKind | "parent" | null;
  setPicker(kind: TaskRelationKind | "parent" | null): void;
  addingLink: boolean;
  setAddingLink(adding: boolean): void;
  addingSubtask: boolean;
  setAddingSubtask(adding: boolean): void;
  load(): void;
}) {
  const { spaceId, people, labels, projects, me } = props;
  const editable = true;
  const change = (next: TaskChange) =>
    props.onUpdate(current, next).catch((error: unknown) => {
      notify({
        message: error instanceof Error ? error.message : "That change didn't save.",
        tone: "error",
      });
      throw error;
    });
  const files = (list: File[]) =>
    uploadTaskFiles(spaceId, current.id, list).then((made) => {
      if (made.length) load();
      return made;
    });
  const parent = detail.ancestors[detail.ancestors.length - 1];
  const propertyProps = {
    spaceId,
    task: current,
    projects,
    setup: props.setups.find((item) => item.project_id === current.project_id),
    people,
    labels,
    onChange: (next: TaskChange) => void change(next).catch(() => undefined),
    onMove: (projectId: string) => props.onMove(current, projectId),
    onLabelMade: props.onLabelMade,
  };
  return (
    <div className="flex flex-col gap-6 px-6 pt-5 pb-12">
      <div className="flex flex-col gap-2">
        {parent ? (
          <Text size="meta" tone="muted">
            {"Subtask of "}
            <InlineLink onClick={() => props.onOpenTask(parent.id)}>
              {`${parent.key} ${parent.title}`}
            </InlineLink>
          </Text>
        ) : null}
        <TaskTitleField
          ref={title}
          title={current.title}
          editable={editable}
          onSave={(next) => change({ title: next })}
        />
      </div>
      <TaskDescription
        spaceId={spaceId}
        taskId={current.id}
        description={current.description}
        editable={editable}
        delay={0}
        onSave={(description) => change({ description })}
        onFiles={files}
        knownTasks={props.taskKeys}
        onOpenTask={(task) => props.onOpenTask(task.id)}
      />
      {layout === "panel" ? (
        <Surface tone="card" edge="hairline" radius="xl" className="p-2">
          <TaskProperties layout="rail" {...propertyProps} />
        </Surface>
      ) : null}
      {editable &&
      ((!detail.subtasks.length && !addingSubtask) ||
        (!detail.relations.length && !picker) ||
        !detail.links.length) ? (
        <SidewaysScroll fade className="gap-1.5">
          {!detail.subtasks.length && !addingSubtask ? (
            <Button
              variant="secondary"
              size="sm"
              icon={Plus}
              onClick={() => setAddingSubtask(true)}
            >
              Add subtask
            </Button>
          ) : null}
          {!detail.relations.length && !picker ? (
            <Button variant="secondary" size="sm" icon={Link2} onClick={() => setPicker("related")}>
              Link task
            </Button>
          ) : null}
          {!detail.links.length ? (
            <Button variant="secondary" size="sm" icon={Plus} onClick={() => setAddingLink(true)}>
              Add link
            </Button>
          ) : null}
        </SidewaysScroll>
      ) : null}
      <div className="flex flex-col gap-2">
        {detail.subtasks.length || addingSubtask ? (
          <TaskSubtasks
            subtasks={detail.subtasks}
            people={people}
            labels={labels}
            editable={editable}
            adding={addingSubtask}
            onAdding={setAddingSubtask}
            onCreate={(name) => props.onCreateSubtask(current, name).then(load)}
            onOpen={(task) => props.onOpenTask(task.id)}
            menu={props.menu}
          />
        ) : null}
        {detail.relations.length || picker ? (
          <TaskRelations
            spaceId={spaceId}
            task={current}
            relations={detail.relations}
            candidates={props.candidates}
            people={people}
            editable={editable}
            picker={picker}
            onPicker={setPicker}
            onOpenTask={props.onOpenTask}
            onSetParent={(other) =>
              void change({ parent_task_id: other.id }).then(load, () => undefined)
            }
            onChanged={load}
          />
        ) : null}
        {current.assignee_agent_id && current.agent_thread_id ? (
          <section aria-label="Work" className="flex flex-col">
            <ListRow
              leading={
                <PersonOrAgentFace agentId={current.assignee_agent_id} people={people} size="xs" />
              }
              label={`${assigneeName(current, people)}'s thread`}
              onOpen={() => {
                const open = openAgentThreadPort.maybe();
                if (open)
                  open(current.assignee_agent_id ?? "", current.agent_thread_id ?? undefined);
                else notify({ message: "Open the agent channel to view this thread" });
              }}
            />
            <TaskArtifacts spaceId={spaceId} threadId={current.agent_thread_id} />
          </section>
        ) : null}
        {detail.links.length ? (
          <TaskLinks
            spaceId={spaceId}
            task={current}
            links={detail.links}
            editable={editable}
            onAdd={() => setAddingLink(true)}
            onChanged={load}
          />
        ) : null}
        {detail.attachments.length ? (
          <TaskFiles
            spaceId={spaceId}
            task={current}
            attachments={detail.attachments}
            editable={editable}
            me={me}
            onUpload={(list) => void files(list)}
            onChanged={load}
          />
        ) : null}
      </div>
      <TaskConversation
        spaceId={spaceId}
        task={current}
        detail={detail}
        people={people}
        labels={labels}
        onFiles={files}
        onPosted={load}
        knownTasks={props.taskKeys}
        onOpenTask={(task) => props.onOpenTask(task.id)}
      />
      {addingLink ? (
        <AddLinkDialog
          onAdd={(url, name) => tasksAPI.addLink(spaceId, current.id, url, name).then(load)}
          onClose={() => setAddingLink(false)}
        />
      ) : null}
    </div>
  );
}
