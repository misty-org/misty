import { create } from "zustand";

export type AgentProposalKind =
  "trigger" | "connector" | "sandbox_setup" | "skill_change" | "dashboard_metric";

export interface AgentProposalItem {
  id: string;
  conversationId: string;
  botId?: string;
  kind: AgentProposalKind;
  title: string;
  summary: string;
  diffPreview?: string;
  payload?: Record<string, unknown>;
  status: "pending" | "approved" | "declined" | "applied";
}

export interface SecretRequestItem {
  id: string;
  conversationId: string;
  agentName: string;
  secretName: string;
  reason: string;
  allowedDomains?: string[];
  status: "pending" | "saved" | "declined";
}

export interface HostProposalsFile {
  proposals?: Array<{
    id: string;
    conversationId: string;
    botId?: string;
    kind: string;
    title: string;
    summary: string;
    diffPreview?: string;
    payload?: Record<string, unknown>;
    status: string;
  }>;
  secretRequests?: Array<{
    id: string;
    conversationId: string;
    agentName: string;
    secretName: string;
    reason: string;
    allowedDomains?: string[];
    status: string;
  }>;
}

const RESOLVED_KEY = "misty.agentProposals.resolved.v1";

function readResolvedMap(): Record<string, string> {
  try {
    const raw = window.localStorage.getItem(RESOLVED_KEY);
    return raw ? (JSON.parse(raw) as Record<string, string>) : {};
  } catch {
    return {};
  }
}

function writeResolvedStatus(id: string, status: string) {
  const map = readResolvedMap();
  map[id] = status;
  try {
    window.localStorage.setItem(RESOLVED_KEY, JSON.stringify(map));
  } catch {}
}

interface ProposalsStore {
  proposals: AgentProposalItem[];
  secretRequests: SecretRequestItem[];
  syncFromHost(conversationId: string, file: HostProposalsFile): void;
  resolveProposal(id: string, status: "approved" | "declined"): void;
  resolveSecretRequest(id: string, status: "saved" | "declined"): void;
}

const VALID_KINDS = new Set<AgentProposalKind>([
  "trigger",
  "connector",
  "sandbox_setup",
  "skill_change",
  "dashboard_metric",
]);

export const useAgentProposalsStore = create<ProposalsStore>((set) => ({
  proposals: [],
  secretRequests: [],
  syncFromHost: (conversationId, file) =>
    set((state) => {
      const resolved = readResolvedMap();
      const nextProps = new Map(state.proposals.map((p) => [p.id, p]));
      for (const raw of file.proposals ?? []) {
        if (!VALID_KINDS.has(raw.kind as AgentProposalKind)) continue;
        const localStatus = resolved[raw.id];
        const status =
          raw.status === "approved" || raw.status === "declined" || raw.status === "applied"
            ? raw.status
            : localStatus === "approved" || localStatus === "declined"
              ? localStatus
              : "pending";
        nextProps.set(raw.id, {
          id: raw.id,
          conversationId: raw.conversationId || conversationId,
          botId: raw.botId || undefined,
          kind: raw.kind as AgentProposalKind,
          title: raw.title,
          summary: raw.summary,
          diffPreview: raw.diffPreview,
          payload: raw.payload,
          status,
        });
      }

      const nextSecrets = new Map(state.secretRequests.map((r) => [r.id, r]));
      for (const raw of file.secretRequests ?? []) {
        const localStatus = resolved[raw.id];
        const status =
          raw.status === "saved" || raw.status === "declined"
            ? raw.status
            : localStatus === "saved" || localStatus === "declined"
              ? localStatus
              : "pending";
        nextSecrets.set(raw.id, {
          id: raw.id,
          conversationId: raw.conversationId || conversationId,
          agentName: raw.agentName || "Agent",
          secretName: raw.secretName,
          reason: raw.reason,
          allowedDomains: raw.allowedDomains,
          status,
        });
      }
      return {
        proposals: Array.from(nextProps.values()),
        secretRequests: Array.from(nextSecrets.values()),
      };
    }),
  resolveProposal: (id, status) => {
    writeResolvedStatus(id, status);
    set((s) => ({
      proposals: s.proposals.map((p) => (p.id === id ? { ...p, status } : p)),
    }));
  },
  resolveSecretRequest: (id, status) => {
    writeResolvedStatus(id, status);
    set((s) => ({
      secretRequests: s.secretRequests.map((r) => (r.id === id ? { ...r, status } : r)),
    }));
  },
}));
