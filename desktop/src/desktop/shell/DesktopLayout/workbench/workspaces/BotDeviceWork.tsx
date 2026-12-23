import { Check, Plus, Square, X } from "lucide-react";
import {
  ActivitySection,
  Badge,
  Button,
  FoldChevron,
  IconButton,
  OptionSelect,
  Pressable,
  RowTools,
  Separator,
  Surface,
  Text,
  Textarea,
} from "@misty/ui";
import { useBotControllerStore } from "./bot_controller";
import type { BotDelegationRecord } from "@misty/work/bots/bot_records";
import { delegationIsOpen, delegationStates } from "@misty/work/bots/delegations";
import { deviceAsleep, noWorkspacesOn } from "@misty/work/bots/run_on_device";
import type { RunOnDeviceForm } from "./use_run_on_device_form";

function WorkCard({
  delegation,
  expanded,
  onToggle,
}: {
  delegation: BotDelegationRecord;
  expanded: boolean;
  onToggle: () => void;
}) {
  const pendingApprovals = delegation.pendingApprovals.filter((a) => a.status === "pending");
  const isActive = delegationIsOpen(delegation);
  const state = delegationStates[delegation.status];

  return (
    <Surface
      tone="none"
      edge="hairline"
      radius="lg"
      data-testid={`device-work-${delegation.delegationId}`}
      className="flex flex-col gap-2 p-2.5"
    >
      <Pressable
        aria-expanded={expanded}
        onClick={onToggle}
        className="flex w-full items-center justify-between gap-2"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <Text bare tone="muted" className="flex flex-none">
            <FoldChevron open={expanded} />
          </Text>
          <div className="min-w-0">
            <Text size="meta" weight="medium" wrap={expanded}>
              {delegation.prompt}
            </Text>
            <Text size="caption" tone="muted">
              {delegation.targetWorkspaceName} on {delegation.targetDeviceName}
            </Text>
          </div>
        </div>
        <Badge tone={state.tone}>{state.label}</Badge>
      </Pressable>

      {pendingApprovals.map((approval) => (
        <Surface
          key={approval.requestId}
          tone="none"
          edge="hairline"
          radius="md"
          className="flex flex-col gap-1.5 p-2"
        >
          <Text size="caption" wrap>
            {approval.summary}
          </Text>
          <div className="flex items-center justify-end gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              icon={X}
              onClick={() =>
                void useBotControllerStore
                  .getState()
                  .answerDelegationApproval(delegation.delegationId, approval.requestId, "deny")
              }
            >
              Deny
            </Button>
            <Button
              size="sm"
              variant="primary"
              icon={Check}
              onClick={() =>
                void useBotControllerStore
                  .getState()
                  .answerDelegationApproval(
                    delegation.delegationId,
                    approval.requestId,
                    "allow_once",
                  )
              }
            >
              Allow
            </Button>
          </div>
        </Surface>
      ))}

      {expanded ? (
        <div className="flex flex-col gap-1.5">
          <Separator />
          {delegation.output ? (
            <Text size="caption" wrap>
              {delegation.output}
            </Text>
          ) : null}
          {delegation.error ? (
            <Text size="caption" tone="danger" wrap>
              {delegation.error}
            </Text>
          ) : null}
          {isActive ? (
            <div className="flex justify-end">
              <Button
                size="sm"
                variant="secondary"
                icon={Square}
                onClick={() =>
                  void useBotControllerStore.getState().cancelDelegation(delegation.delegationId)
                }
              >
                Stop
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </Surface>
  );
}

/** What a Bot runs on the owner's devices, and a form to run more. */
export function BotDeviceWork({
  work,
  form,
}: {
  work: readonly BotDelegationRecord[];
  form: RunOnDeviceForm;
}) {
  const { device, workspace } = form;
  const problem = !device
    ? undefined
    : !device.online
      ? deviceAsleep(device.name)
      : workspace
        ? undefined
        : noWorkspacesOn(device.name);
  return (
    <ActivitySection
      title="On your devices"
      subject={work.length > 0 ? String(work.length) : undefined}
      end={
        form.devices.length > 0 ? (
          <RowTools>
            <IconButton label="Run on a device" onClick={() => form.setWriting((open) => !open)}>
              <Plus />
            </IconButton>
          </RowTools>
        ) : undefined
      }
    >
      {form.writing && device ? (
        <Surface tone="none" edge="hairline" radius="lg" className="mb-2 flex flex-col gap-2 p-2.5">
          <OptionSelect
            aria-label="Device"
            value={device.id}
            options={form.devices.map((item) => ({
              value: item.id,
              label: item.online ? item.name : `${item.name}, asleep or offline`,
            }))}
            onValueChange={form.pickDevice}
          />
          {workspace ? (
            <OptionSelect
              aria-label="Workspace"
              value={workspace.id}
              options={form.workspaces.map((item) => ({ value: item.id, label: item.name }))}
              onValueChange={form.pickWorkspace}
            />
          ) : null}
          <Textarea
            aria-label="What should it do?"
            placeholder="What should it do?"
            rows={3}
            value={form.prompt}
            onChange={(event) => form.setPrompt(event.target.value)}
          />
          {problem ? (
            <Text role="status" size="caption" tone="muted" wrap>
              {problem}
            </Text>
          ) : null}
          <div className="flex items-center justify-end gap-1.5">
            <Button size="sm" variant="secondary" onClick={() => form.setWriting(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={!form.ready || form.starting}
              onClick={() => void form.run()}
            >
              Run
            </Button>
          </div>
        </Surface>
      ) : null}
      {work.length === 0 ? (
        <Text size="meta" tone="muted" className="px-1 py-1" wrap>
          Nothing yet. Pick a device and a workspace for this Bot to work in.
        </Text>
      ) : (
        <div className="flex flex-col gap-1.5">
          {work.map((item) => (
            <WorkCard
              key={item.delegationId}
              delegation={item}
              expanded={Boolean(form.opened[item.delegationId])}
              onToggle={() => form.toggle(item.delegationId)}
            />
          ))}
        </div>
      )}
    </ActivitySection>
  );
}
