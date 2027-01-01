import { useState } from "react";
import { Disclosure, RowGroupStack } from "@misty-ui/desktop";
import type { ChatPull } from "@misty/agent-kit/build/fixes";
import type { ChatProof } from "@misty/agent-kit/build/proof";
import { PullRequestControls, useChatPull } from "./PullRequestControls";
import { ProofSection, useChatProof } from "./ProofSection";
import { pullBadge } from "./pullWords";
import { useReviewChat } from "./useReview";

function pullPart(data: ChatPull | undefined): string {
  if (!data?.pull) return "Pull request";
  return `#${data.pull.number} ${pullBadge(data.pull).label.toLowerCase()}`;
}

function proofPart(proof: ChatProof | undefined): string {
  const checks = proof?.checks ?? [];
  const passed = checks.filter((check) => check.state === "passed" && !check.stale).length;
  if (checks.length) return `${passed} of ${checks.length} checks passed`;
  const more = (proof?.items.length ?? 0) + (proof?.pictures.length ?? 0);
  return more ? "proof" : "";
}

/** One line over a chat's changes that opens to its pull request and its proof. */
export function ChatReview({ threadId }: { threadId: string }) {
  const chat = useReviewChat(threadId);
  const pull = useChatPull(chat);
  const proof = useChatProof(chat);
  const [open, setOpen] = useState(false);
  if (!chat) return null;
  return (
    <div className="shrink-0 border-b border-[var(--workbench-divider)] px-2 py-1">
      <Disclosure
        kind="row"
        open={open}
        onOpenChange={setOpen}
        title={[pullPart(pull.data), proofPart(proof.data)].filter(Boolean).join(", ")}
      >
        <RowGroupStack className="misty-scrollbar-stable max-h-[45vh] overflow-y-auto px-1 pb-2">
          <PullRequestControls threadId={threadId} />
          <ProofSection threadId={threadId} />
        </RowGroupStack>
      </Disclosure>
    </div>
  );
}
