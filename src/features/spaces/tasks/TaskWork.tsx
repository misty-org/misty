import { useEffect, useState } from "react";
import { Bot, Link2, Play, Plus } from "lucide-react";
import {
  Badge,
  Button,
  InlineLink,
  ListRow,
  SidewaysScroll,
  Surface,
  TaskDispatchDialog,
  Text,
  notify,
  type TaskDispatchMode,
} from "@misty/ui";
import { openAgentThreadPort } from "@/features/spaces/overview/section_ports";
import { useHostsStore } from "@/features/account";
import { taskDispatchPort } from "./project_ports";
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
  const [dispatchMode, setDispatchMode] = useState<TaskDispatchMode | null>(null);
  const [dispatchBusy, setDispatchBusy] = useState(false);
  const [dispatchError, setDispatchError] = useState<string | undefined>();
  const [executions, setExecutions] = useState<
    Array<{
      id: string;
      owner_user_id: string;
      agent_display_name: string;
      status: string;
      progress_summary: string;
    }>
  >([]);
  const dispatch = taskDispatchPort.maybe();
  const devices = useHostsStore((s) => s.devices);

  useEffect(() => {
    let active = true;
    void tasksAPI
      .listExecutions(spaceId, current.id)
      .then((res) => {
        if (active && Array.isArray(res?.executions)) {
          setExecutions(res.executions);
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [spaceId, current.id]);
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
        {dispatch || executions.length ? (
          <section aria-label="Agent execution" className="flex flex-col gap-2">
            {dispatch && (
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  size="md"
                  variant="secondary"
                  icon={Play}
                  onClick={() => {
                    setDispatchError(undefined);
                    setDispatchMode("run_in_work");
                  }}
                >
                  Run in Work
                </Button>
                <Button
                  size="md"
                  variant="quiet"
                  icon={Bot}
                  onClick={() => {
                    setDispatchError(undefined);
                    setDispatchMode("assign_agent");
                  }}
                >
                  Assign to agent
                </Button>
              </div>
            )}
            {executions.length > 0 ? (
              <div className="flex flex-col gap-1">
                {executions.map((exec) => (
                  <div
                    key={exec.id}
                    className="flex items-center justify-between gap-2 rounded-md border border-border bg-surface-subtle px-2.5 py-1.5"
                  >
                    <div className="flex min-w-0 flex-col">
                      <Text size="caption" weight="medium" className="truncate">
                        {exec.agent_display_name}
                      </Text>
                      {exec.progress_summary ? (
                        <Text size="caption" tone="muted" className="truncate">
                          {exec.progress_summary}
                        </Text>
                      ) : null}
                    </div>
                    <Badge
                      tone={
                        exec.status === "running"
                          ? "blue"
                          : exec.status === "needs_you" || exec.status === "pending_review"
                            ? "amber"
                            : exec.status === "completed"
                              ? "green"
                              : exec.status === "failed"
                                ? "red"
                                : undefined
                      }
                    >
                      {exec.status.replace(/_/g, " ")}
                    </Badge>
                  </div>
                ))}
              </div>
            ) : null}
          </section>
        ) : null}

        {dispatch && dispatchMode ? (
          <TaskDispatchDialog
            open
            onOpenChange={(open) => {
              if (!open) setDispatchMode(null);
            }}
            taskKey={current.key}
            taskTitle={current.title}
            humanAssigneeName={current.assignee_user_id ? assigneeName(current, people) : undefined}
            initialMode={dispatchMode}
            workspaces={[{ value: "default", label: "Current workspace" }]}
            checkoutsByWorkspace={{ default: [{ value: "default", label: "Default checkout" }] }}
            lastCheckoutByWorkspace={dispatch.getLastCheckouts(me || "local")}
            existingSessions={dispatch.listSessions().map((s) => ({
              value: s.sessionId,
              label: `${s.agentName} · ${s.workspaceName}`,
            }))}
            agents={people.agents.map((a) => ({ value: a.id, label: a.name }))}
            devices={[
              { value: "local", label: "This computer" },
              ...devices
                .filter((d) => d.online && d.remote_control)
                .map((d) => ({ value: `device:${d.id}`, label: d.name || d.id })),
            ]}
            busy={dispatchBusy}
            error={dispatchError}
            onConfirm={(confirmed) => {
              setDispatchBusy(true);
              setDispatchError(undefined);
              const chosenAgent = people.agents.find((p) => p.id === confirmed.agentId);
              void dispatch
                .confirmAndQueueTaskDispatch({
                  scope: me || "local",
                  account: me || "local",
                  spaceId,
                  taskId: current.id,
                  taskKey: current.key,
                  workspaceName: "Workspace",
                  agentDisplayName: chosenAgent?.name ?? "Agent",
                  provider: "claude",
                  confirmed,
                })
                .then(async (res) => {
                  try {
                    await tasksAPI.createExecution(spaceId, current.id, res.sharedPayload);
                  } catch {
                    // Local durable queue still succeeded
                  }
                  setExecutions((prev) => [
                    {
                      id: res.executionId,
                      owner_user_id: me || "",
                      agent_display_name: res.sharedPayload.agent_display_name,
                      status: res.sharedPayload.status,
                      progress_summary: res.sharedPayload.progress_summary,
                    },
                    ...prev,
                  ]);
                  if (confirmed.mode === "assign_agent" && confirmed.agentId) {
                    void change({ assignee_agent_id: confirmed.agentId }).catch(() => {});
                  }
                  setDispatchMode(null);
                  notify({ message: `Queued ${current.key} in Work.` });
                })
                .catch((err) => {
                  setDispatchError(err instanceof Error ? err.message : String(err));
                })
                .finally(() => setDispatchBusy(false));
            }}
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
