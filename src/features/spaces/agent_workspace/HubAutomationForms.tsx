import { useState } from "react";
import type { ReviewedWorkflow } from "./workflow_files";
import {
  Button,
  WorkflowResultPreview,
  WorkflowTimeLimit,
  WorkflowTimeLimitPicker,
  AutomationSchedulePicker,
  AutomationTemplatePicker,
  automationScheduleDraft,
  automationExpression,
  nextAutomationTime,
  ChoiceGroup,
  Field,
  Input,
  Textarea,
  OptionSelect,
  ToolSuspense,
  lazyTool,
  Switch,
  Text,
  SettingsRow,
  IconButton,
} from "@misty/ui";
import { Plus, Trash2 } from "lucide-react";
import {
  workflowTemplates,
  type WorkflowTemplate,
  type WorkflowStep,
  type AutomationSchedule,
} from "./hub_automation";

const within = (text: string, limit: number) =>
  Boolean(text.trim()) && new TextEncoder().encode(text.trim()).length <= limit;
export function ScheduleForm({
  busy,
  schedule,
  duplicate,
  ready,
  canSavePaused,
  destinationChanged,
  submit,
  close,
}: {
  busy: boolean;
  schedule?: AutomationSchedule;
  duplicate?: boolean;
  ready: boolean;
  canSavePaused: boolean;
  destinationChanged?: boolean;
  submit: (form: { name: string; message: string; schedule: string; enabled: boolean }) => void;
  close: () => void;
}) {
  const [name, setName] = useState(
    duplicate && schedule ? ("Copy of " + schedule.name).slice(0, 200) : (schedule?.name ?? ""),
  );
  const [message, setMessage] = useState(schedule?.message ?? "");
  const [enabled, setEnabled] = useState(duplicate ? false : (schedule?.enabled ?? true));
  const [timing, setTiming] = useState(() => automationScheduleDraft(schedule?.schedule));
  const expression = automationExpression(timing);
  const cadence =
    schedule && expression === automationExpression(automationScheduleDraft(schedule.schedule))
      ? schedule.schedule
      : expression;
  const unchanged =
    schedule &&
    !duplicate &&
    !destinationChanged &&
    schedule.name === name.trim() &&
    schedule.message === message.trim() &&
    schedule.schedule === cadence &&
    schedule.enabled === enabled;
  const disabled =
    unchanged ||
    busy ||
    !(enabled ? ready : canSavePaused) ||
    !name.trim() ||
    !within(message, 32000) ||
    !within(cadence, 160) ||
    !nextAutomationTime(cadence, new Date());
  return (
    <div className="flex flex-col gap-3">
      {!schedule && !name && !message && (
        <AutomationTemplatePicker
          disabled={busy}
          onSelect={(template) => {
            setName(template.name);
            setMessage(template.prompt);
            setTiming({
              preset: template.preset,
              time: template.time ?? "09:00",
              dayOfWeek: template.dayOfWeek ?? "0",
              customSchedule: "",
            });
          }}
        />
      )}
      <Field label="Name">
        <Input
          aria-label="Schedule name"
          disabled={busy}
          value={name}
          maxLength={200}
          placeholder="Daily review"
          onChange={(event) => setName(event.target.value)}
        />
      </Field>
      <AutomationSchedulePicker
        value={timing}
        onChange={setTiming}
        enabled={enabled}
        disabled={busy}
      />
      <Field
        label="Message"
        error={message.trim() && !within(message, 32000) ? "Use at most 32,000 bytes." : undefined}
      >
        <Textarea
          rows={3}
          aria-label="Schedule message"
          value={message}
          disabled={busy}
          onChange={(event) => setMessage(event.target.value)}
        />
      </Field>
      <SettingsRow
        label="Enabled"
        description={
          enabled
            ? "Each run opens a new thread in this channel."
            : "No automatic runs until you resume."
        }
      >
        <Switch
          aria-label="Schedule enabled"
          checked={enabled}
          disabled={busy}
          onCheckedChange={setEnabled}
        />
      </SettingsRow>
      <div className="flex flex-wrap gap-2">
        <Button
          disabled={disabled}
          variant="primary"
          onClick={() =>
            submit({ name: name.trim(), message: message.trim(), schedule: cadence, enabled })
          }
        >
          {schedule && !duplicate ? "Save changes" : "Create schedule"}
        </Button>
        <Button disabled={busy} onClick={close}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

type DraftStep = WorkflowStep & { split?: boolean };
const emptyStep = (): DraftStep => ({ name: "", message: "", needs_review: true });

function preparedSteps(steps: DraftStep[]): WorkflowStep[] {
  const parallel = steps.some((s, i) => i && s.split);
  let branch = 1;
  return steps.map((step, i) => {
    if (i && step.split) branch++;
    return {
      name: step.name.trim(),
      message: step.message.trim(),
      needs_review: step.needs_review,
      ...(step.timeout_ms ? { timeout_ms: step.timeout_ms } : {}),
      ...(parallel ? { branch } : {}),
    };
  });
}

function removeStep(list: DraftStep[], i: number) {
  const next = list.filter((_, index) => index !== i);
  if (next[i]) next[i] = { ...next[i], split: i > 0 && (next[i].split || list[i]?.split) };
  return next;
}
const WorkflowFileEditor = lazyTool(() => import("./WorkflowFileEditor"));

export function WorkflowForm({
  definitions,
  setDefinitions,
  spaceId,
  account,
  privateChannel,
  ready,
  busy,
  start,
}: {
  ready: boolean;
  busy: boolean;
  spaceId: string;
  account: string;
  privateChannel: boolean;
  start: (template: WorkflowTemplate, definition?: ReviewedWorkflow) => void;
  definitions: boolean;
  setDefinitions: (open: boolean) => void;
}) {
  const [selected, setSelected] = useState(workflowTemplates[0]!.workflow_id);
  const [file, setFile] = useState<ReviewedWorkflow>();
  const active = selected === "file" ? file : undefined;
  const template =
    active?.template ?? workflowTemplates.find((item) => item.workflow_id === selected);
  const [name, setName] = useState("");
  const [steps, setSteps] = useState<DraftStep[]>([{ ...emptyStep(), needs_review: false }]);
  const workflow = template ?? {
    workflow_id: "custom",
    workflow_name: name.trim(),
    steps: preparedSteps(steps),
  };
  const branches = workflow.steps.at(-1)?.branch;
  const timed = workflow.steps.some((s) => s.timeout_ms);
  const misplaced = workflow.steps.some(
    (s, i, list) => s.timeout_ms && i + 1 < list.length && s.branch === list[i + 1]?.branch,
  );
  const valid =
    (!(branches || timed) || privateChannel) &&
    !misplaced &&
    Boolean(workflow.workflow_name) &&
    workflow.steps.every((step) => within(step.name, 256) && within(step.message, 32000));
  const change = (index: number, patch: Partial<DraftStep>) =>
    setSteps((list) => list.map((step, i) => (i === index ? { ...step, ...patch } : step)));
  return (
    <>
      <div className="flex flex-wrap items-end gap-2">
        <Field label="Workflow" className="min-w-0 grow basis-44">
          <OptionSelect
            aria-label="Choose workflow"
            disabled={busy}
            value={selected}
            onValueChange={setSelected}
            options={[
              ...workflowTemplates.map((item) => ({
                value: item.workflow_id,
                label: item.workflow_name,
              })),
              { value: "custom", label: "Custom workflow" },
              ...(file ? [{ value: "file", label: file.name + " (v" + file.version + ")" }] : []),
            ]}
          />
        </Field>
        <Button variant="secondary" disabled={busy} onClick={() => setDefinitions(true)}>
          Definitions
        </Button>
      </div>
      {definitions && (
        <ToolSuspense label="Open definitions" what="workflow definitions">
          <WorkflowFileEditor
            spaceId={spaceId}
            account={account}
            initial={active?.name}
            seed={workflow}
            parameterizedSource={active?.parameterizedSource}
            onClose={() => setDefinitions(false)}
            onUse={(next) => {
              setFile(next);
              setSelected("file");
              setDefinitions(false);
            }}
          />
        </ToolSuspense>
      )}
      {active && (
        <Text size="control" wrap weight="medium">
          {active.template.workflow_name}
        </Text>
      )}
      {template ? (
        template.steps.map((step, i) => (
          <div key={i}>
            {step.branch && step.branch !== template.steps[i - 1]?.branch && (
              <Text wrap size="meta" tone="muted">
                Branch {step.branch}
              </Text>
            )}
            <Text wrap size="control" tone="bright" weight="medium">
              {i + 1}. {step.name}
            </Text>
            <Text size="meta" wrap className="whitespace-pre-wrap break-words">
              {step.message}
            </Text>
            <WorkflowTimeLimit milliseconds={step.timeout_ms} />
            {step.needs_review ? (
              <Text size="meta" wrap tone="muted">
                Wait for my approval
              </Text>
            ) : null}
          </div>
        ))
      ) : (
        <>
          <Field label="Workflow name">
            <Input
              aria-label="Workflow name"
              maxLength={200}
              disabled={busy}
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          {steps.map((step, i) => (
            <div key={i} className="grid gap-2">
              <div className="flex items-center justify-between">
                <Text size="control" weight="medium">
                  {branches ? "Branch " + workflow.steps[i]?.branch + " / " : ""}Step {i + 1}
                </Text>
                {steps.length > 1 ? (
                  <IconButton
                    label={`Remove step ${i + 1}`}
                    disabled={busy}
                    onClick={() => setSteps((list) => removeStep(list, i))}
                  >
                    <Trash2 />
                  </IconButton>
                ) : null}
              </div>
              {i > 0 && (
                <ChoiceGroup
                  label={`Thread for step ${i + 1}`}
                  fill
                  value={step.split ? "new" : "continue"}
                  disabled={busy}
                  onChange={(value) => change(i, { split: value === "new" })}
                  options={[
                    { value: "continue", label: "Continue thread" },
                    { value: "new", label: "New parallel branch" },
                  ]}
                />
              )}
              <Input
                aria-label={`Step ${i + 1} name`}
                value={step.name}
                maxLength={256}
                placeholder="Step name"
                disabled={busy}
                onChange={(event) => change(i, { name: event.target.value })}
              />
              <Textarea
                aria-label={`Step ${i + 1} message`}
                rows={3}
                value={step.message}
                placeholder="What should the agent do?"
                disabled={busy}
                onChange={(event) => change(i, { message: event.target.value })}
              />
              {step.message.trim() && !within(step.message, 32000) ? (
                <Text tone="danger" wrap>
                  Use at most 32,000 bytes per prompt.
                </Text>
              ) : null}
              {(step.timeout_ms || !steps[i + 1] || steps[i + 1]?.split) && (
                <WorkflowTimeLimitPicker
                  step={i + 1}
                  value={step.timeout_ms}
                  disabled={busy}
                  onChange={(timeout_ms) => change(i, { timeout_ms })}
                />
              )}
              <ChoiceGroup
                label={`When to queue step ${i + 1}`}
                fill
                value={step.needs_review ? "review" : "queue"}
                disabled={busy}
                onChange={(value) => change(i, { needs_review: value === "review" })}
                options={[
                  { value: "queue", label: "Queue in order" },
                  { value: "review", label: "Ask me first" },
                ]}
              />
            </div>
          ))}
          {steps.length < 12 ? (
            <Button
              variant="quiet"
              icon={Plus}
              disabled={busy}
              onClick={() => setSteps((list) => [...list, emptyStep()])}
            >
              Add step
            </Button>
          ) : null}
        </>
      )}
      <Text size="meta" tone="muted" wrap>
        {branches
          ? `${branches} private threads can run at once on the same computer. Each queues its prompts in order until a review. Declining stops all unqueued prompts. Use separate working folders for edits.`
          : "Prompts share one new channel thread. Steps queue in order until a review. Only you can approve the next prompts."}
      </Text>
      {branches && (
        <WorkflowResultPreview
          fields={workflow.steps.at(-1)?.output_fields}
          join={workflow.steps.at(-1)?.output_join}
        />
      )}
      {timed && (
        <Text size="meta" tone={misplaced || !privateChannel ? "danger" : "muted"} wrap>
          {misplaced
            ? "Only the last step in each thread can have a time limit."
            : !privateChannel
              ? "Choose a private agent channel for timed steps."
              : "The time limit starts when the selected computer starts the step. Waiting for tool approval counts. Timed steps require an updated host."}
        </Text>
      )}
      {branches && !privateChannel && !timed && (
        <Text size="meta" tone="danger" wrap>
          Choose a private agent channel to run parallel branches.
        </Text>
      )}
      <Button
        disabled={!ready || busy || !valid}
        variant="primary"
        onClick={() => start(workflow, active)}
      >
        Start workflow
      </Button>
    </>
  );
}
