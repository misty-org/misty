import { useState } from "react";
import {
  Button,
  ChoiceGroup,
  Field,
  Input,
  Textarea,
  OptionSelect,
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

const presets = [
  { value: "@hourly", label: "Hourly · on the hour" },
  { value: "@daily", label: "Daily · midnight UTC" },
  { value: "0 9 * * 1-5", label: "Weekdays · 09:00 UTC" },
  { value: "@weekly", label: "Sunday · midnight UTC" },
  { value: "custom", label: "Custom schedule" },
];
const within = (text: string, limit: number) =>
  Boolean(text.trim()) && new TextEncoder().encode(text.trim()).length <= limit;
export function ScheduleForm({
  busy,
  schedule,
  ready,
  canSavePaused,
  submit,
  close,
}: {
  busy: boolean;
  schedule?: AutomationSchedule;
  ready: boolean;
  canSavePaused: boolean;
  submit: (form: { name: string; message: string; schedule: string; enabled: boolean }) => void;
  close: () => void;
}) {
  const [name, setName] = useState(schedule?.name ?? "");
  const [message, setMessage] = useState(schedule?.message ?? "");
  const [enabled, setEnabled] = useState(schedule?.enabled ?? true);
  const [custom, setCustom] = useState(schedule?.schedule ?? "");
  const [repeat, setRepeat] = useState(
    schedule
      ? (presets.find((item) => item.value === schedule.schedule)?.value ?? "custom")
      : "@daily",
  );
  const cadence = repeat === "custom" ? custom.trim() : repeat;
  const disabled =
    busy ||
    !(enabled ? ready : canSavePaused) ||
    !name.trim() ||
    !within(message, 32000) ||
    !within(cadence, 160);
  return (
    <div className="flex flex-col gap-3">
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
      <Field label="Repeat">
        <OptionSelect
          aria-label="Repeat"
          value={repeat}
          options={presets}
          onValueChange={setRepeat}
          disabled={busy}
        />
      </Field>
      {repeat === "custom" ? (
        <>
          <Field label="Repeat in UTC">
            <Input
              aria-label="Repeat in UTC"
              value={custom}
              onChange={(event) => setCustom(event.target.value)}
              maxLength={160}
              placeholder="0 9 * * 1-5"
              disabled={busy}
            />
          </Field>
          <Text wrap size="meta" tone="muted">
            Use every:30m for half-hour intervals, or enter a five-field cron expression in UTC.
          </Text>
        </>
      ) : null}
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
          {schedule ? "Save changes" : "Create schedule"}
        </Button>
        <Button disabled={busy} onClick={close}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

const emptyStep = (): WorkflowStep => ({ name: "", message: "", needs_review: true });
export function WorkflowForm({
  ready,
  busy,
  start,
}: {
  ready: boolean;
  busy: boolean;
  start: (template: WorkflowTemplate) => void;
}) {
  const [selected, setSelected] = useState(workflowTemplates[0]!.workflow_id);
  const template = workflowTemplates.find((item) => item.workflow_id === selected);
  const [name, setName] = useState("");
  const [steps, setSteps] = useState<WorkflowStep[]>([{ ...emptyStep(), needs_review: false }]);
  const workflow = template ?? {
    workflow_id: "custom",
    workflow_name: name.trim(),
    steps: steps.map((step) => ({ ...step, name: step.name.trim(), message: step.message.trim() })),
  };
  const valid =
    Boolean(workflow.workflow_name) &&
    workflow.steps.every((step) => within(step.name, 256) && within(step.message, 32000));
  const change = (index: number, patch: Partial<WorkflowStep>) =>
    setSteps((list) => list.map((step, i) => (i === index ? { ...step, ...patch } : step)));
  return (
    <>
      <Field label="Workflow">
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
          ]}
        />
      </Field>
      {template ? (
        template.steps.map((step, i) => (
          <div key={step.name}>
            <Text wrap size="control" tone="bright" weight="medium">
              {i + 1}. {step.name}
            </Text>
            <Text size="meta" wrap>
              {step.message}
            </Text>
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
                  Step {i + 1}
                </Text>
                {steps.length > 1 ? (
                  <IconButton
                    label={`Remove step ${i + 1}`}
                    disabled={busy}
                    onClick={() => setSteps((list) => list.filter((_, index) => index !== i))}
                  >
                    <Trash2 />
                  </IconButton>
                ) : null}
              </div>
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
        Prompts share one new channel thread. Steps queue in order until a review. Only you can
        approve the next prompts.
      </Text>
      <Button disabled={!ready || busy || !valid} variant="primary" onClick={() => start(workflow)}>
        Start workflow
      </Button>
    </>
  );
}
