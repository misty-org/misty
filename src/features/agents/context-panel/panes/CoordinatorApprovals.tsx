import { Text } from "@misty/ui";
import { useTurnView } from "@/features/agents/turns/turn_items_store";
import { TurnApprovalCard } from "@/features/agents/turns/TurnApprovalCard";
import type { WorkerPrompts } from "./use_coordinator_history";

// Only a live engine prompt gets controls. Advice is private, untrusted text
// that cannot supply a target, a prompt, an action or a permission grant.
export function CoordinatorApprovals({ worker }: { worker: WorkerPrompts }) {
  const turn = useTurnView(worker.workerId, false);
  if (!turn || turn.ended) return null;
  return turn.approvals
    .filter((item) => worker.prompts.includes(item.requestId))
    .map((item) => (
      <div key={item.requestId} className="grid min-w-0 gap-1.5">
        {worker.advice?.prompt === item.requestId ? (
          <Text size="meta" wrap tone="muted">
            {worker.advice.choice === "approve"
              ? "Coordinator suggests allowing this once. "
              : "Coordinator suggests denying this. "}
            {worker.advice.reason}
          </Text>
        ) : null}
        <TurnApprovalCard runId={worker.workerId} item={item} />
      </div>
    ));
}
