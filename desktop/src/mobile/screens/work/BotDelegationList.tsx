import { Badge, Button, Surface, Text } from "@misty/ui";
import type {
  ApprovalDecisionValue,
  HostDurableBotDelegation,
} from "@/features/account/remote_devices";

/** The work a Bot has handed to other computers, with the approvals each piece waits on. */
export function BotDelegationList({
  delegations,
  onAnswer,
  onCancel,
}: {
  delegations: HostDurableBotDelegation[];
  onAnswer: (
    delegation: HostDurableBotDelegation,
    requestId: string,
    decision: ApprovalDecisionValue,
  ) => void;
  onCancel: (delegation: HostDurableBotDelegation) => void;
}) {
  if (delegations.length === 0) return null;
  return (
    <div className="flex flex-col gap-2 border-b border-border/60 px-3 py-2">
      <Text size="caption" weight="medium" tone="muted">
        Delegated work ({delegations.length})
      </Text>
      {delegations.map((del) => {
        const pending = (del.pending_approvals ?? []).filter((a) => a.status === "pending");
        return (
          <Surface
            key={del.delegation_id}
            tone="card"
            radius="lg"
            className="flex flex-col gap-1.5 border border-border/60 px-2.5 py-2"
          >
            <div className="flex items-center justify-between gap-2">
              <Text size="meta" weight="medium">
                {del.target_workspace_name} on {del.target_device_name}
              </Text>
              <Badge
                tone={
                  del.status === "completed"
                    ? "green"
                    : del.status === "needs_input" || del.status === "offline_blocked"
                      ? "amber"
                      : undefined
                }
              >
                {del.status}
              </Badge>
            </div>
            {del.output ? (
              <Text size="caption" tone="muted" wrap>
                {del.output}
              </Text>
            ) : null}
            {del.error ? (
              <Text size="caption" tone="danger" wrap>
                {del.error}
              </Text>
            ) : null}
            {pending.map((apr) => (
              <div key={apr.request_id} className="flex flex-col gap-1 pt-1">
                <Text size="caption" wrap>
                  {apr.summary}
                </Text>
                <div className="flex items-center justify-end gap-1.5">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => onAnswer(del, apr.request_id, "deny")}
                  >
                    Deny
                  </Button>
                  <Button
                    size="sm"
                    variant="primary"
                    onClick={() => onAnswer(del, apr.request_id, "allow_once")}
                  >
                    Allow
                  </Button>
                </div>
              </div>
            ))}
            {del.status === "running" || del.status === "accepted" ? (
              <div className="flex justify-end">
                <Button size="sm" variant="quiet" onClick={() => onCancel(del)}>
                  Stop child
                </Button>
              </div>
            ) : null}
          </Surface>
        );
      })}
    </div>
  );
}
