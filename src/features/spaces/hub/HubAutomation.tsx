import { useEffect, useState } from "react";
import {
  Button,
  Field,
  FieldError,
  OptionSelect,
  PaneLoading,
  RowGroupSection,
  Surface,
  Text,
  useConfirmDelete,
} from "@misty/ui";
import { RefreshCw } from "lucide-react";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import {
  hubAutomation as api,
  reviewSteps,
  sameSchedule,
  type AutomationSchedule,
} from "./hub_automation";
import { useAutomationHistory, useAutomationTargets, type AutomationProps } from "./use_automation";
import { ScheduleForm, WorkflowForm } from "./HubAutomationForms";

function HubAutomationPanel({
  spaceId,
  channels,
  mode,
  openThread,
  accountId,
}: AutomationProps & { accountId: string }) {
  const workflows = mode === "workflows";
  const target = useAutomationTargets(spaceId, channels);
  const { channel, setChannel, host, setComputer, hosts, available, canQueue, destination } =
    target;
  const history = useAutomationHistory(spaceId, accountId, mode);
  const { tasks, runs, busy, act, error, save, update, loaded } = history;
  const [form, setForm] = useState<AutomationSchedule | "new">();
  const editing = form && form !== "new" ? form : undefined;
  const stale = editing && !tasks.some((task) => sameSchedule(task, editing));
  const { confirm, dialog } = useConfirmDelete();
  const blocked = busy || !loaded || !history.available;
  const selectedChannel = available.find((c) => c.id === channel);
  const selectedComputer = hosts.find((d) => d.id === host);
  const readable = (id: string) =>
    channels.some((c) => c.space_id === spaceId && c.id === id && c.readable !== false);
  const shownRuns = runs.filter((run) => readable(run.channel_id));
  const shownTasks = tasks.filter((task) => readable(task.channel_id));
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
    if (!editing && !channel && available.length === 1) setChannel(available[0]!.id);
  }, [channel, available, editing, setChannel]);
  useEffect(() => {
    // Freeze a default once displayed. Presence changes must never redirect a draft.
    if (host) setComputer(host);
  }, [host, setComputer]);
  const remove = (item: AutomationSchedule) =>
    void confirm({
      title: `Delete ${item.name}?`,
      what: "Future runs stop. Existing threads stay in the channel.",
      onConfirm: () =>
        act(async () => {
          await api.remove(spaceId, item.id, item.config_version);
          history.setTasks((before) => before.filter((task) => task.id !== item.id));
        }),
    });
  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {!workflows && !form ? (
          <Button
            disabled={blocked}
            onClick={() => {
              setChannel(available.length === 1 ? available[0]!.id : "");
              setComputer(undefined);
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
                  label: c.title + (c.audience === "single" ? " · Single" : ""),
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
                  label: (h.name || "Computer") + (h.online ? "" : " · Offline"),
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
              ready={ready && !blocked}
              busy={busy}
              start={(template) =>
                void act(async () => {
                  if (!canQueue(channel, host)) return;
                  update(await api.start(spaceId, channel, host, template));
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
                busy={busy}
                ready={ready && !blocked && !stale}
                canSavePaused={Boolean(selectedChannel) && !blocked && !stale}
                close={() => setForm(undefined)}
                submit={(values) =>
                  void act(async () => {
                    save(
                      await api.save(
                        spaceId,
                        { ...values, channel_id: channel, target_device_id: host || undefined },
                        editing?.id,
                        editing?.config_version,
                      ),
                    );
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
        <RowGroupSection title="Your workflows">
          {shownRuns.length === 0 ? (
            <Text size="meta" wrap tone="muted">
              Your workflow history will appear here.
            </Text>
          ) : null}
          {shownRuns.map((run) => {
            const pending = run.pending_approval;
            const steps = reviewSteps(run);
            const canApprove = canQueue(run.channel_id, run.target_device_id) && steps.length > 0;
            const decide = (approved: boolean) => {
              if (!pending || !steps.length || (approved && !canApprove)) return;
              void act(async () =>
                update(await api.decide(spaceId, run.id, pending.step_id, approved)),
              );
            };
            return (
              <Surface
                key={run.id}
                tone="card"
                radius="xl"
                className="mb-2 flex min-w-0 flex-col gap-2 p-3"
              >
                <Text weight="medium" wrap>
                  {run.workflow_name}
                </Text>
                <Text size="meta" tone="muted" wrap>
                  {destination(run.channel_id, run.target_device_id)} ·{" "}
                  {new Date(run.started_at).toLocaleString()}
                </Text>
                {run.steps.map((step, index) => (
                  <div key={step.id || index}>
                    <Text size="control" wrap weight="medium">
                      {index + 1}. {step.name} ·{" "}
                      {step.status === "waiting_approval" ? "Needs review" : step.status}
                    </Text>
                    {step.message ? (
                      <Text size="meta" wrap>
                        {step.message}
                      </Text>
                    ) : null}
                    {step.error ? <FieldError message={step.error} /> : null}
                  </div>
                ))}
                {pending ? (
                  steps.length ? (
                    <Text size="meta" wrap>
                      Approval queues{" "}
                      {steps.length === 1
                        ? pending.title
                        : `${steps.length} steps starting with ${pending.title}`}
                      , even if the previous step is running. Review the thread first.
                    </Text>
                  ) : (
                    <FieldError message="The review step changed. Refresh before you respond." />
                  )
                ) : (
                  <Text size="meta" wrap>
                    {run.status === "queued"
                      ? "Prompts queued. Check the thread for results."
                      : run.status}
                  </Text>
                )}
                {pending && steps.length && !canApprove ? (
                  <Text size="meta" wrap>
                    Check channel access and the selected computer before approving.
                  </Text>
                ) : null}
                <div className="flex flex-wrap gap-2">
                  {run.thread_id ? (
                    <Button
                      disabled={busy}
                      onClick={() => openThread(run.channel_id, run.thread_id!)}
                    >
                      Open thread
                    </Button>
                  ) : null}
                  {pending && steps.length > 0 ? (
                    <>
                      <Button
                        disabled={busy || !canApprove}
                        variant="primary"
                        onClick={() => decide(true)}
                      >
                        {steps.length > 1 ? `Approve ${steps.length} steps` : "Approve step"}
                      </Button>
                      <Button disabled={busy} onClick={() => decide(false)}>
                        Decline
                      </Button>
                    </>
                  ) : null}
                </div>
              </Surface>
            );
          })}
        </RowGroupSection>
      ) : !form ? (
        <RowGroupSection title="Your schedules">
          {!shownTasks.length ? (
            <Text size="meta" wrap tone="muted">
              No schedules yet.
            </Text>
          ) : null}
          {shownTasks.map((task) => {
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
                <Text wrap>{task.message}</Text>
                <Text wrap size="meta" tone="muted">
                  {task.schedule} ·{" "}
                  {task.enabled
                    ? task.next_run_at
                      ? "Next " + new Date(task.next_run_at).toLocaleString()
                      : "Waiting for next run"
                    : "Paused"}
                </Text>
                {task.last_error ? (
                  <FieldError message={task.last_error} />
                ) : task.last_run_at ? (
                  <Text size="meta" wrap>
                    Last queued {new Date(task.last_run_at).toLocaleString()}
                  </Text>
                ) : null}
                {!runnable ? (
                  <Text wrap size="meta">
                    Choose a writable channel and a computer with remote control before running.
                  </Text>
                ) : null}
                <div className="flex flex-wrap gap-2">
                  <Button
                    disabled={blocked || !runnable}
                    onClick={() =>
                      void act(async () => {
                        const result = await api.runNow(spaceId, task.id, task.config_version);
                        if (history.alive.current && result.thread_id)
                          openThread(task.channel_id, result.thread_id);
                      }, true)
                    }
                  >
                    Run now
                  </Button>
                  <Button
                    disabled={blocked || !writable || (!task.enabled && !runnable)}
                    onClick={() =>
                      void act(async () => {
                        save(
                          await api.save(
                            spaceId,
                            { ...task, enabled: !task.enabled },
                            task.id,
                            task.config_version,
                          ),
                        );
                      })
                    }
                  >
                    {task.enabled ? "Pause" : "Resume"}
                  </Button>
                  <Button
                    disabled={blocked}
                    onClick={() => {
                      setForm(task);
                      setChannel(task.channel_id);
                      setComputer(task.target_device_id ?? "");
                    }}
                  >
                    Edit
                  </Button>
                  <Button disabled={blocked} variant="quiet" onClick={() => remove(task)}>
                    Delete
                  </Button>
                </div>
              </Surface>
            );
          })}
        </RowGroupSection>
      ) : null}
      {dialog}
    </div>
  );
}

export function HubAutomation(props: AutomationProps) {
  const { user, transitioning } = useAuth();
  const allowed = useSpacesStore(
    (state) => !state.referenceOnly && state.spaces.some((space) => space.id === props.spaceId),
  );
  if (!user?.id || transitioning || !allowed)
    return <Text wrap>Sign in and connect to this Space to manage automation.</Text>;
  return (
    <HubAutomationPanel
      key={JSON.stringify([user.id, props.spaceId, props.mode])}
      accountId={user.id}
      {...props}
    />
  );
}
