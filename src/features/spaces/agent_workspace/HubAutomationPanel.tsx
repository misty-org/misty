import { useEffect, useRef, useState } from "react";
import {
  Button,
  AutomationScheduleDetails,
  Field,
  FieldError,
  OptionSelect,
  PaneLoading,
  WorkflowInbox,
  Surface,
  Text,
  useConfirmDelete,
  WorkbenchItems,
} from "@misty/ui";
import { RefreshCw } from "lucide-react";
import {
  hubAutomation as api,
  workflowThreads,
  sameSchedule,
  type AutomationSchedule,
} from "./hub_automation";
import { useAutomationHistory, useAutomationTargets, type AutomationProps } from "./use_automation";
import { ScheduleForm, WorkflowForm } from "./HubAutomationForms";
import { workflowOutput } from "./workflow_output";
import { workflowInboxRun } from "./workflow_inbox_run";
import { verifyWorkflow } from "./workflow_files";
import { ScheduleRuns } from "./ScheduleRuns";
import { ScheduleRunHistory } from "./ScheduleRunHistory";
import { StrayAutomations } from "./StrayAutomations";
import { useAutomationOwners } from "./automation_owners";
import { stopWorkflowTarget } from "./workflow_checkpoints";
import { WorkflowCheckpointsStrip } from "./WorkflowCheckpointsStrip";

export function HubAutomationPanel({
  spaceId,
  channels,
  mode,
  workspace,
  createSignal,
  searchQuery,
  onEditingChange,
  openThread,
  accountId,
}: AutomationProps & { accountId: string }) {
  const workflows = mode === "workflows";
  const target = useAutomationTargets(spaceId, channels);
  const { channel, setChannel, host, setComputer, hosts, available, canQueue, destination } =
    target;
  const history = useAutomationHistory(spaceId, accountId, mode);
  const { tasks, runs, busy, act, error, save, update, loaded } = history;
  const owners = useAutomationOwners(accountId, spaceId, workspace);
  const [form, setForm] = useState<AutomationSchedule | "new">();
  const lastCreateSignal = useRef(createSignal ?? 0);
  useEffect(() => {
    if (createSignal && createSignal !== lastCreateSignal.current) {
      lastCreateSignal.current = createSignal;
      setDuplicate(false);
      setForm("new");
    }
  }, [createSignal]);
  const [started, setStarted] = useState<string>();
  const [revision, setRevision] = useState(0);
  // Only an unresolved start can be retried. Each confirmed start gets a
  // fresh key, even when intentionally running the same template twice.
  const attempt = useRef<{ signature: string; id: ReturnType<typeof crypto.randomUUID> } | null>(
    null,
  );
  const [definitions, setDefinitions] = useState(false);
  const locked = !!form || busy || definitions;
  useEffect(() => {
    onEditingChange?.(locked);
    return () => onEditingChange?.(false);
  }, [locked, onEditingChange]);
  const [duplicate, setDuplicate] = useState(false);
  const editing = form && form !== "new" ? form : undefined;
  const stale = editing && !tasks.some((task) => sameSchedule(task, editing));
  const { confirm, dialog } = useConfirmDelete();
  const blocked = busy || !loaded || !history.available;
  const selectedChannel = available.find((c) => c.id === channel);
  const selectedComputer = hosts.find((d) => d.id === host);
  const readable = (id: string) =>
    channels.some((c) => c.space_id === spaceId && c.id === id && c.readable !== false);
  const privateChannel = (id: string) =>
    channels.some((c) => c.space_id === spaceId && c.id === id && c.audience === "single");
  const visibleRuns = runs.filter(
    (run) =>
      readable(run.channel_id) &&
      (!run.steps.some((step) => step.branch || step.timeout_ms) || privateChannel(run.channel_id)),
  );
  const shownRuns = visibleRuns.filter((run) => owners.here(run.id));
  const query = (searchQuery ?? "").trim().toLowerCase();
  const shownTasks = tasks.filter(
    (task) =>
      readable(task.channel_id) &&
      owners.here(task.id) &&
      (!query ||
        task.name.toLowerCase().includes(query) ||
        task.message.toLowerCase().includes(query) ||
        task.schedule.toLowerCase().includes(query)),
  );
  // Only a workflow that waits for an answer still needs one. The rest is history.
  const strays = owners.strays(
    workflows
      ? visibleRuns
          .filter((run) => run.status === "waiting_approval")
          .map((run) => ({ id: run.id, name: run.workflow_name }))
      : tasks.filter((task) => readable(task.channel_id)),
  );
  const own = workspace?.projectId
    ? available.filter((c) => c.project_id === workspace.projectId)
    : [];
  const usual = own.length === 1 ? own : available;
  const usualChannel = usual.length === 1 ? usual[0]!.id : "";
  const canReviewDraft =
    !editing ||
    (readable(editing.channel_id) &&
      history.available &&
      tasks.some((task) => task.id === editing.id));
  useEffect(() => {
    if (!canReviewDraft) setForm(undefined);
  }, [canReviewDraft]);
  const ready = canQueue(channel, host);
  const offline = selectedComputer && !selectedComputer.online;
  useEffect(() => {
    if (!editing && !channel && usualChannel) setChannel(usualChannel);
  }, [channel, usualChannel, editing, setChannel]);
  useEffect(() => {
    // Freeze a default once displayed. Presence changes must never redirect a draft.
    if (host) setComputer(host);
  }, [host, setComputer]);
  const edit = (task: AutomationSchedule, copy = false) => {
    setDuplicate(copy);
    setForm(task);
    setChannel(task.channel_id);
    setComputer(task.target_device_id ?? "");
  };
  const toggle = (task: AutomationSchedule) =>
    void act(async () => {
      save(
        await api.save(spaceId, { ...task, enabled: !task.enabled }, task.id, task.config_version),
      );
    });
  const runNow = (task: AutomationSchedule) =>
    void act(async () => {
      if (!canQueue(task.channel_id, task.target_device_id)) return;
      const result = await api.runNow(spaceId, task.id, task.config_version);
      if (history.alive.current) {
        setRevision((value) => value + 1);
        if (result.thread_id) openThread(task.channel_id, result.thread_id);
      }
    }, true);
  const remove = (item: AutomationSchedule) =>
    void confirm({
      title: `Delete ${item.name}?`,
      what: "Future runs stop. Existing threads stay in the channel.",
      onConfirm: () =>
        act(async () => {
          await api.remove(spaceId, item.id, item.config_version);
          owners.forget(item.id);
          history.setTasks((before) => before.filter((task) => task.id !== item.id));
        }),
    });
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {mode === "schedules" && !form ? (
          <Button
            disabled={blocked}
            onClick={() => {
              setChannel(usualChannel);
              setComputer(undefined);
              setDuplicate(false);
              setForm("new");
            }}
          >
            New schedule
          </Button>
        ) : null}
        <Button
          variant="quiet"
          icon={RefreshCw}
          disabled={!loaded || busy}
          onClick={history.refresh}
        >
          Refresh
        </Button>
      </div>
      {error ? <FieldError message={error} /> : null}
      {workflows || (form && canReviewDraft) ? (
        <Surface tone="card" radius="xl" className="flex min-w-0 flex-col gap-3 p-3">
          <Field label="Agent channel">
            <OptionSelect
              aria-label="Choose channel"
              placeholder="Choose channel"
              disabled={!available.length || busy}
              value={selectedChannel?.id ?? ""}
              onValueChange={setChannel}
              options={[
                ...(!selectedChannel
                  ? [{ value: "", label: "Choose channel", disabled: true }]
                  : []),
                ...available.map((c) => ({
                  value: c.id,
                  label: c.title + (c.audience === "single" ? " (single)" : ""),
                })),
              ]}
            />
          </Field>
          <Field label="Run on">
            <OptionSelect
              aria-label="Choose computer"
              disabled={!hosts.length || busy}
              placeholder="Choose computer"
              value={selectedComputer?.id ?? ""}
              onValueChange={setComputer}
              options={[
                ...(!selectedComputer
                  ? [{ value: "", label: "Choose computer", disabled: true }]
                  : []),
                ...hosts.map((h) => ({
                  value: h.id,
                  label: (h.name || "Computer") + (h.online ? "" : " (offline)"),
                })),
              ]}
            />
          </Field>
          {!available.length ? (
            <Text size="meta" wrap>
              Add an agent channel you can write in to get started.
            </Text>
          ) : target.error ? (
            <FieldError message="Computers couldn’t load. Refresh to check your devices." />
          ) : !target.loaded ? (
            <PaneLoading inline label="Loading computers" />
          ) : !hosts.length ? (
            <Text size="meta" wrap>
              Enable remote control on a signed-in computer to queue runs.
            </Text>
          ) : host && !selectedComputer ? (
            <Text wrap size="meta">
              That computer isn’t available. Choose another computer.
            </Text>
          ) : offline ? (
            <Text size="meta" wrap>
              The selected computer is offline. Prompts wait for it to reconnect.
            </Text>
          ) : null}
          {workflows ? (
            <WorkflowForm
              definitions={definitions}
              setDefinitions={setDefinitions}
              account={accountId}
              privateChannel={privateChannel(channel)}
              spaceId={spaceId}
              ready={ready && !blocked}
              busy={busy}
              start={(template, definition) =>
                void act(async () => {
                  const parallel = !!template.steps[0]?.branch;
                  const timed = template.steps.some((step) => step.timeout_ms);
                  if (!canQueue(channel, host) || ((parallel || timed) && !privateChannel(channel)))
                    return;
                  if (definition) {
                    if (
                      accountId !== definition.owner.account ||
                      spaceId !== definition.owner.spaceId
                    )
                      throw new Error("Reopen the definition in the original Space.");
                    await verifyWorkflow(definition);
                    if (!history.alive.current) return;
                  }
                  const signature = JSON.stringify([
                    spaceId,
                    channel,
                    host,
                    template,
                    definition?.revision,
                  ]);
                  if (attempt.current?.signature !== signature)
                    attempt.current = { signature, id: crypto.randomUUID() };
                  const result = await api.start(
                    spaceId,
                    channel,
                    host,
                    template,
                    attempt.current.id,
                  );
                  if (
                    result.channel_id !== channel ||
                    (result.target_device_id && result.target_device_id !== host) ||
                    (timed &&
                      (result.target_device_id !== host ||
                        result.steps.length !== template.steps.length ||
                        result.steps.some(
                          (step, i) => step.timeout_ms !== template.steps[i]?.timeout_ms,
                        ))) ||
                    (parallel &&
                      (!workflowThreads(result)?.size ||
                        result.steps.length !== template.steps.length ||
                        JSON.stringify(result.steps.at(-1)?.output_fields) !==
                          JSON.stringify(template.steps.at(-1)?.output_fields) ||
                        JSON.stringify(result.steps.at(-1)?.output_join) !==
                          JSON.stringify(template.steps.at(-1)?.output_join) ||
                        result.steps.some((step, i) => step.branch !== template.steps[i]?.branch)))
                  )
                    throw new Error("Workflow destination changed. Refresh before starting again.");
                  owners.claim(result.id);
                  update(result);
                  setStarted(result.id);
                  attempt.current = null;
                })
              }
            />
          ) : (
            <>
              {stale ? (
                <FieldError message="This schedule changed. Cancel and reopen it to review the latest version." />
              ) : null}
              <ScheduleForm
                key={editing?.id ?? "new"}
                schedule={editing}
                duplicate={duplicate}
                destinationChanged={
                  !!editing &&
                  (channel !== editing.channel_id || host !== (editing.target_device_id ?? ""))
                }
                busy={busy}
                ready={ready && !blocked && !stale}
                canSavePaused={Boolean(selectedChannel) && !blocked && !stale}
                close={() => setForm(undefined)}
                submit={(values) =>
                  void act(async () => {
                    const saved = await api.save(
                      spaceId,
                      { ...values, channel_id: channel, target_device_id: host || undefined },
                      duplicate ? undefined : editing?.id,
                      duplicate ? undefined : editing?.config_version,
                    );
                    if (duplicate || !editing) owners.claim(saved.id);
                    save(saved);
                    setForm(undefined);
                  })
                }
              />
            </>
          )}
        </Surface>
      ) : null}
      {!loaded ? (
        <PaneLoading label="Loading automation" />
      ) : !history.available ? null : workflows ? (
        <>
          <WorkflowInbox
            key={started}
            loadOlder={history.olderRuns}
            busy={busy}
            runs={shownRuns.map((run) => ({
              ...workflowInboxRun(run, {
                spaceId,
                canQueue,
                destination,
                openThread,
                act,
                update,
                checkpointScope: spaceId,
              }),
              readOutput: workflowOutput(
                run,
                spaceId,
                accountId,
                channels.find((c) => c.id === run.channel_id && c.space_id === spaceId),
              ),
            }))}
          />
          {shownRuns[0] && <WorkflowCheckpointsStrip scope={spaceId} runId={shownRuns[0].id} />}
        </>
      ) : mode === "runs" ? (
        <div hidden={!!form}>
          <ScheduleRuns
            tasks={shownTasks}
            channels={channels}
            target={target}
            busy={blocked || !!form}
            revision={revision}
            openThread={openThread}
            edit={edit}
            toggle={toggle}
            runNow={runNow}
            stopTracking={(task, run, current) =>
              void confirm({
                title: `Stop tracking this run of ${task.name}?`,
                what: "The agent can keep working in its thread. Future runs stay scheduled as before.",
                confirmLabel: "Stop tracking run",
                onConfirm: () =>
                  act(async () => {
                    if (!current() || task.created_by !== accountId || task.space_id !== spaceId)
                      throw new Error("Return to the original Space and refresh run history.");
                    try {
                      const stopResult = await stopWorkflowTarget({
                        targetKind: "step",
                        targetId: run.id,
                        stopFn: async () => {
                          await api.cancelRun(task, run);
                          return true;
                        },
                      });
                      if (stopResult.outcome === "failed")
                        throw new Error(stopResult.error || "Could not stop run.");
                    } finally {
                      if (history.alive.current && current()) setRevision((value) => value + 1);
                    }
                  }),
              })
            }
          />
        </div>
      ) : !form ? (
        <WorkbenchItems
          label="schedules"
          dateHeading="Last run"
          empty="No automations yet"
          rows={shownTasks.map((task) => {
            const scheduleChannel = channels.find((c) => c.id === task.channel_id);
            const channelName = scheduleChannel?.title;
            const device = hosts.find((d) => d.id === task.target_device_id);
            return {
              id: task.id,
              name: task.name,
              status: task.enabled ? "Enabled" : "Paused",
              subtitle: destination(task.channel_id, task.target_device_id),
              timestamp: task.last_run_at ? Date.parse(task.last_run_at) : undefined,
              dateLabel: task.last_run_at
                ? new Date(task.last_run_at).toLocaleString()
                : "Never run",
              keywords: [task.message, task.schedule].join(" "),
              facets: {
                Computer: device?.name || "Unavailable",
                Agent: channelName || "Unavailable",
                "Last run": task.last_error
                  ? "Failed"
                  : task.last_status || (task.last_run_at ? "Queued" : "Never"),
              },
              details: () => {
                const runnable = canQueue(task.channel_id, task.target_device_id);
                const writable = available.some((c) => c.id === task.channel_id);
                return (
                  <Surface
                    key={task.id}
                    tone="card"
                    radius="xl"
                    className="mb-2 flex min-w-0 flex-col gap-2 p-3"
                  >
                    <Text wrap weight="medium">
                      {task.name}
                    </Text>
                    <Text wrap size="meta" tone="muted">
                      {destination(task.channel_id, task.target_device_id)}
                    </Text>
                    <AutomationScheduleDetails
                      expression={task.schedule}
                      enabled={task.enabled}
                      last={task.last_run_at}
                      next={task.next_run_at}
                      error={task.last_error}
                      offline={device?.online === false}
                      prompt={task.message}
                    />
                    {loaded && history.available && (
                      <ScheduleRunHistory
                        key={JSON.stringify([task.id, task.channel_id, task.config_version])}
                        task={task}
                        agentChannel={scheduleChannel}
                        openThread={openThread}
                      />
                    )}
                    {!runnable ? (
                      <Text wrap size="meta">
                        Choose a writable channel and a computer with remote control before running.
                      </Text>
                    ) : null}
                    <div className="flex flex-wrap gap-2">
                      <Button disabled={blocked || !runnable} onClick={() => runNow(task)}>
                        Run now
                      </Button>
                      <Button
                        disabled={blocked || !writable || (!task.enabled && !runnable)}
                        onClick={() => toggle(task)}
                      >
                        {task.enabled ? "Pause" : "Resume"}
                      </Button>
                      <Button disabled={blocked} onClick={() => edit(task)}>
                        Edit
                      </Button>
                      <Button
                        disabled={blocked || !writable}
                        variant="quiet"
                        onClick={() => edit(task, true)}
                      >
                        Duplicate
                      </Button>
                      <Button disabled={blocked} variant="quiet" onClick={() => remove(task)}>
                        Delete
                      </Button>
                    </div>
                  </Surface>
                );
              },
            };
          })}
        />
      ) : null}
      {loaded && history.available && !form ? (
        <StrayAutomations items={strays} disabled={busy} onAdd={owners.claim} />
      ) : null}
      {dialog}
    </div>
  );
}
