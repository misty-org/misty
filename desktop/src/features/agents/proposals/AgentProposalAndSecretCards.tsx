import { useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { Check, KeyRound, Lock, ShieldAlert, X } from "lucide-react";
import { Badge, Button, CodeBlock, Input, Spinner, Text, notify } from "@misty-ui/desktop";
import type { GlobalAiMessage } from "@/features/agents/transcript";
import { upsertSecretMetadata } from "@/features/agents/secrets/secretMetadataStore";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { executeApproveProposal, executeDeclineProposal } from "./agentProposalActions";
import {
  useAgentProposalsStore,
  type AgentProposalItem,
  type AgentProposalKind,
  type HostProposalsFile,
  type SecretRequestItem,
} from "./agentProposalsStore";

const KIND_LABELS: Record<AgentProposalKind, string> = {
  trigger: "Trigger proposal",
  connector: "MCP service proposal",
  sandbox_setup: "Bot computer setup proposal",
  skill_change: "Skill change proposal",
  dashboard_metric: "Dashboard metric proposal",
};

export function AgentProposalAndSecretCards({
  conversationId,
  botId,
  messages,
  onSendFollowup,
}: {
  conversationId: string;
  botId?: string;
  messages?: readonly GlobalAiMessage[];
  onSendFollowup?: (message: string) => void;
}) {
  const proposals = useAgentProposalsStore(
    useShallow((s) =>
      s.proposals.filter((p) => p.conversationId === conversationId && p.status === "pending"),
    ),
  );
  const secretRequests = useAgentProposalsStore(
    useShallow((s) =>
      s.secretRequests.filter((r) => r.conversationId === conversationId && r.status === "pending"),
    ),
  );
  const syncFromHost = useAgentProposalsStore((s) => s.syncFromHost);
  const resolveSecretRequest = useAgentProposalsStore((s) => s.resolveSecretRequest);
  const [secretValues, setSecretValues] = useState<Record<string, string>>({});
  const [busyId, setBusyId] = useState<string | null>(null);

  const messageCount = messages?.length ?? 0;

  useEffect(() => {
    if (!conversationId || !hasTauriInternals()) return;
    let active = true;
    const load = () => {
      void invoke<HostProposalsFile>("agent_proposals_list", { conversationId })
        .then((file) => {
          if (active && file) syncFromHost(conversationId, file);
        })
        .catch(() => undefined);
    };
    load();
    const timer = window.setInterval(load, 3000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [conversationId, messageCount, syncFromHost]);

  if (proposals.length === 0 && secretRequests.length === 0) return null;

  const approveProposal = async (item: AgentProposalItem) => {
    if (busyId) return;
    setBusyId(item.id);
    try {
      await executeApproveProposal(item, { botId, onSendFollowup });
    } finally {
      setBusyId(null);
    }
  };

  const declineProposal = async (item: AgentProposalItem) => {
    if (busyId) return;
    setBusyId(item.id);
    try {
      await executeDeclineProposal(item, { onSendFollowup });
    } finally {
      setBusyId(null);
    }
  };

  const submitSecret = async (req: SecretRequestItem) => {
    const rawValue = (secretValues[req.id] ?? "").trim();
    if (!rawValue || busyId) return;
    setBusyId(req.id);
    try {
      const allowedDomains = (req.allowedDomains ?? [])
        .map((d) => d.trim().toLowerCase())
        .filter(Boolean);
      // Seal directly on this computer's local vault with enforced allowedDomains — NEVER send value into chat or logs.
      await invoke("host_workflows", {
        asked: JSON.stringify({
          do: "secret.set",
          name: req.secretName,
          value: rawValue,
          allowedDomains,
        }),
      });
      upsertSecretMetadata(req.secretName, {
        allowedDomains,
        bumpVersion: true,
        note: "Sealed via agent request card",
      });
      if (hasTauriInternals()) {
        await invoke("agent_proposal_resolve", {
          id: req.id,
          kind: "secret_request",
          status: "saved",
        }).catch(() => undefined);
      }
      setSecretValues((prev) => {
        const next = { ...prev };
        delete next[req.id];
        return next;
      });
      resolveSecretRequest(req.id, "saved");
      notify({ message: `Sealed secret ${req.secretName} locally on this computer.` });
      onSendFollowup?.(
        `Secret "${req.secretName}" was saved securely in the local vault on this computer. Reference it by name via secrets.http or workflows without asking for its value.`,
      );
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Couldn't seal that secret locally.",
      });
    } finally {
      setBusyId(null);
    }
  };

  const declineSecret = async (req: SecretRequestItem) => {
    if (busyId) return;
    setBusyId(req.id);
    try {
      if (hasTauriInternals()) {
        await invoke("agent_proposal_resolve", {
          id: req.id,
          kind: "secret_request",
          status: "declined",
        }).catch(() => undefined);
      }
      resolveSecretRequest(req.id, "declined");
      onSendFollowup?.(`Declined providing secret "${req.secretName}".`);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div className="mb-2 flex flex-col gap-2">
      {proposals.map((item) => (
        <div
          key={item.id}
          className="flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover p-3"
        >
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <ShieldAlert className="text-tone-amber" aria-hidden="true" />
              <Text size="meta" weight="medium">
                {item.title}
              </Text>
              <Badge tone="amber">{KIND_LABELS[item.kind]}</Badge>
            </div>
          </div>
          <Text size="caption" tone="muted" wrap>
            {item.summary}
          </Text>
          {item.diffPreview ? (
            <div className="max-h-40 overflow-auto rounded-[var(--radius-sm)]">
              <CodeBlock code={item.diffPreview} />
            </div>
          ) : null}
          <div className="flex items-center justify-end gap-2">
            {busyId === item.id ? <Spinner label="Applying the answer" size="sm" /> : null}
            <Button
              variant="secondary"
              size="sm"
              icon={X}
              disabled={busyId !== null}
              onClick={() => void declineProposal(item)}
            >
              Decline
            </Button>
            <Button
              variant="primary"
              size="sm"
              icon={Check}
              disabled={busyId !== null}
              onClick={() => void approveProposal(item)}
            >
              Approve
            </Button>
          </div>
        </div>
      ))}

      {secretRequests.map((req) => (
        <div
          key={req.id}
          className="flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover p-3"
        >
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <KeyRound className="text-tone-blue" aria-hidden="true" />
              <Text size="meta" weight="medium">
                {req.agentName} requested secret {req.secretName}
              </Text>
              <Badge tone="blue">
                <Lock aria-hidden="true" />
                Local vault only
              </Badge>
            </div>
          </div>
          <Text size="caption" tone="muted" wrap>
            {req.reason} The value is sealed on this computer and never enters the chat or logs.
          </Text>
          {req.allowedDomains?.length ? (
            <Text size="caption" tone="muted">
              Allowed domains (enforced): {req.allowedDomains.join(", ")}
            </Text>
          ) : null}
          <form
            className="flex items-center gap-2"
            onSubmit={(event) => {
              event.preventDefault();
              void submitSecret(req);
            }}
          >
            <Input
              type="password"
              autoComplete="off"
              aria-label={`Secret value for ${req.secretName}`}
              placeholder={`Paste ${req.secretName} value…`}
              value={secretValues[req.id] ?? ""}
              disabled={busyId === req.id}
              onChange={(e) => setSecretValues((prev) => ({ ...prev, [req.id]: e.target.value }))}
            />
            {busyId === req.id ? <Spinner label="Saving the answer" size="sm" /> : null}
            <Button
              variant="secondary"
              size="sm"
              disabled={busyId === req.id}
              onClick={() => void declineSecret(req)}
            >
              Decline
            </Button>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              disabled={busyId === req.id || !(secretValues[req.id] ?? "").trim()}
            >
              Save securely
            </Button>
          </form>
        </div>
      ))}
    </div>
  );
}
