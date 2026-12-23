import { Check, Plus, Square, X } from "lucide-react";
import {
  ActivitySection,
  Badge,
  Button,
  FoldChevron,
  IconButton,
  Input,
  OptionSelect,
  Pressable,
  RowTools,
  Separator,
  Surface,
  Text,
} from "@misty/ui";
import type { BotCatalogWorkspace } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";
import type { BotDelegationRecord } from "@misty/work/bots/bot_records";
import { delegationIsOpen, delegationStates } from "@misty/work/bots/delegations";
import { workspaceKey, type BotDelegationForm } from "./use_bot_delegation_form";

function DelegationCard({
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
      data-testid={`delegation-card-${delegation.delegationId}`}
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
            <Text size="meta" weight="medium">
              {delegation.targetWorkspaceName}
            </Text>
            <Text size="caption" tone="muted">
              {delegation.targetDeviceName}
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
                Cancel child
              </Button>
            </div>
          ) : null}
        </div>
      ) : null}
    </Surface>
  );
}

/** The work a Bot handed to workspaces on other computers, and a form to hand over more. */
export function BotDelegations({
  delegations,
  workspaces,
  form,
}: {
  delegations: readonly BotDelegationRecord[];
  workspaces: readonly BotCatalogWorkspace[];
  form: BotDelegationForm;
}) {
  return (
    <ActivitySection
      title="Delegations"
      subject={delegations.length > 0 ? String(delegations.length) : undefined}
      end={
        workspaces.length > 0 ? (
          <RowTools>
            <IconButton label="Delegate" onClick={() => form.setAddingDelegation((v) => !v)}>
              <Plus />
            </IconButton>
          </RowTools>
        ) : undefined
      }
    >
      {form.addingDelegation && workspaces.length > 0 ? (
        <Surface tone="none" edge="hairline" radius="lg" className="mb-2 flex flex-col gap-2 p-2.5">
          <OptionSelect
            aria-label="Target workspace"
            value={form.delegationTargetKey || workspaceKey(workspaces[0]!)}
            options={workspaces.map((ws) => ({ value: workspaceKey(ws), label: ws.label }))}
            onValueChange={form.setDelegationTargetKey}
          />
          <Input
            placeholder="Task prompt for workspace worker"
            value={form.delegationPrompt}
            onChange={(e) => form.setDelegationPrompt(e.target.value)}
          />
          <div className="flex items-center justify-end gap-1.5">
            <Button size="sm" variant="secondary" onClick={() => form.setAddingDelegation(false)}>
              Cancel
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={form.dispatchingDelegation}
              onClick={() => void form.dispatch()}
            >
              Dispatch
            </Button>
          </div>
        </Surface>
      ) : null}
      {delegations.length === 0 ? (
        <Text size="meta" tone="muted" className="px-1 py-1">
          No cross-device delegations yet.
        </Text>
      ) : (
        <div className="flex flex-col gap-1.5">
          {delegations.map((del) => (
            <DelegationCard
              key={del.delegationId}
              delegation={del}
              expanded={Boolean(form.expandedDelegations[del.delegationId])}
              onToggle={() =>
                form.setExpandedDelegations((prev) => ({
                  ...prev,
                  [del.delegationId]: !prev[del.delegationId],
                }))
              }
            />
          ))}
        </div>
      )}
    </ActivitySection>
  );
}
