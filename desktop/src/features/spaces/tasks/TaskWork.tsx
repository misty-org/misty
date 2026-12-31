import { useState } from "react";
import { GitCompareArrows, Link2, Play, Plus } from "lucide-react";
import { Button, InlineLink, SidewaysScroll, Text, cn } from "@misty-ui/desktop";
import { workDraftPort } from "@/shared/lib/workDraftPort";
import { tasksAPI } from "./tasksApi";
import { WorkDraftDialog } from "./WorkDraftDialog";
import { taskPrompt } from "@misty/work/tasks/taskPrompt";
import { TaskConversation } from "./TaskConversation";
import { TaskDocumentsSection } from "./TaskDocumentsSection";
import { TaskProperties } from "./TaskProperties";
import { TaskFiles, TaskRelations, TaskSubtasks } from "./TaskSections";
import { AddLinkDialog, TaskLinks } from "./TaskLinks";
import { TaskDescription, TaskTitleField } from "./TaskWriting";
import { uploadTaskFiles } from "./taskFiles";
import type {
  SpaceTask,
  TaskChange,
  TaskDetail,
  TaskRelationKind,
} from "@misty/work/tasks/taskTypes";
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
  const { spaceId, people, labels, teams, me } = props;
  const canDraft = Boolean(workDraftPort.maybe());
  const [drafting, setDrafting] = useState(false);
  const editable = true;
  const change = (next: TaskChange) => props.onUpdate(current, next);
  const files = (list: File[]) =>
    uploadTaskFiles(spaceId, current.id, list).then((made) => {
      if (made.length) load();
      return made;
    });
  const parent = detail.ancestors[detail.ancestors.length - 1];
  return (
    <div
      className={cn(
        "flex flex-col gap-5",
        layout === "page" ? "px-6 pt-12 pb-16" : "px-4 pt-3 pb-10",
      )}
    >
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
        onSave={(description) => change({ description })}
        onFiles={files}
        knownTasks={props.taskKeys}
        onOpenTask={(task) => props.onOpenTask(task.id)}
      />
      {layout === "panel" ? (
        <TaskProperties
          chips
          spaceId={spaceId}
          task={current}
          teams={teams}
          setups={props.setups}
          people={people}
          labels={labels}
          projects={props.projects}
          cycles={props.cycles}
          onChange={(next) => void change(next).catch(() => undefined)}
          onMove={(teamId) => props.onMove(current, teamId)}
          onLabelMade={props.onLabelMade}
        />
      ) : null}
      {editable ? (
        <SidewaysScroll fade className="-mx-2 gap-1">
          {!detail.subtasks.length && !addingSubtask ? (
            <Button variant="quiet" size="sm" icon={Plus} onClick={() => setAddingSubtask(true)}>
              Add subtask
            </Button>
          ) : null}
          {!detail.relations.length && !picker ? (
            <Button
              variant="quiet"
              size="sm"
              icon={GitCompareArrows}
              onClick={() => setPicker("related")}
            >
              Link task
            </Button>
          ) : null}
          {!detail.links.length ? (
            <Button variant="quiet" size="sm" icon={Link2} onClick={() => setAddingLink(true)}>
              Add link
            </Button>
          ) : null}
          {canDraft ? (
            <Button variant="quiet" size="sm" icon={Play} onClick={() => setDrafting(true)}>
              Run in Work
            </Button>
          ) : null}
        </SidewaysScroll>
      ) : null}
      <div className="flex flex-col gap-3">
        <TaskDocumentsSection
          spaceId={spaceId}
          taskId={current.id}
          taskTitle={current.title}
          editable={editable}
        />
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
            onDuplicateOf={(other) => props.onDuplicateOf(current, other)}
            onChanged={load}
          />
        ) : null}
        {drafting ? (
          <WorkDraftDialog
            spaceId={spaceId}
            title={`Run ${current.key} in Work`}
            prompt={taskPrompt(
              current,
              teams.find((item) => item.id === current.team_id),
            )}
            onClose={() => setDrafting(false)}
          />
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
        me={me}
        followed={props.followed}
        onFollow={props.onFollow}
        onFiles={files}
        onPosted={load}
        onSubtask={(name, description) =>
          props.onCreateSubtask(current, name, description).then(load)
        }
        onDescription={(description) => change({ description }).then(load)}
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
