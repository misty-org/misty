import { notify } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import { readSkillContent } from "./skillManagement";

export type SkillGovernanceMode = "frozen" | "supervised" | "self_evolving";

export interface SkillVersionEntry {
  version: number;
  savedAt: number;
  note: string;
  content: string;
}

export interface PendingSkillChange {
  id: string;
  skillId: string;
  skillName: string;
  source: "agent" | "repo";
  authorLabel: string;
  repoUrl?: string;
  targetCommit?: string;
  hostProposalId?: string;
  summary: string;
  beforeContent: string;
  afterContent: string;
  createdAt: number;
}

interface HostProposalRecord {
  id: string;
  conversationId?: string;
  botId?: string;
  kind: string;
  title: string;
  summary: string;
  diffPreview?: string;
  payload?: Record<string, unknown>;
  status: string;
}

interface HostProposalsFile {
  proposals?: HostProposalRecord[];
}

const HISTORY_KEY = "misty.skillStore.history.v1";
const POLICY_KEY = "misty.skillStore.governance.v1";
const PENDING_KEY = "misty.skillStore.pendingChanges.v1";
const FOLLOWED_REPOS_KEY = "misty.skillStore.followedRepos.v1";

export function readSkillGovernanceMode(): SkillGovernanceMode {
  try {
    const raw = window.localStorage.getItem(POLICY_KEY);
    if (raw === "frozen" || raw === "supervised" || raw === "self_evolving") return raw;
  } catch {}
  return "supervised";
}

export function writeSkillGovernanceMode(mode: SkillGovernanceMode) {
  try {
    window.localStorage.setItem(POLICY_KEY, mode);
  } catch {}
  if (hasTauriInternals()) {
    void invoke("skill_governance_set", { mode }).catch(() => undefined);
  }
}

export async function loadSkillGovernanceModeFromHost(): Promise<SkillGovernanceMode> {
  if (hasTauriInternals()) {
    try {
      const hostMode = await invoke<string>("skill_governance_get");
      if (hostMode === "frozen" || hostMode === "supervised" || hostMode === "self_evolving") {
        try {
          window.localStorage.setItem(POLICY_KEY, hostMode);
        } catch {}
        return hostMode;
      }
    } catch {}
  }
  return readSkillGovernanceMode();
}

export function readSkillHistory(skillId: string): SkillVersionEntry[] {
  try {
    const raw = window.localStorage.getItem(HISTORY_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, SkillVersionEntry[]>) : {};
    return Array.isArray(map[skillId]) ? map[skillId]! : [];
  } catch {
    return [];
  }
}

export function recordSkillVersion(
  skillId: string,
  content: string,
  note: string,
): SkillVersionEntry[] {
  if (!content.trim()) return readSkillHistory(skillId);
  try {
    const raw = window.localStorage.getItem(HISTORY_KEY);
    const map = raw ? (JSON.parse(raw) as Record<string, SkillVersionEntry[]>) : {};
    const list = Array.isArray(map[skillId]) ? [...map[skillId]!] : [];
    if (list[0]?.content === content) return list;
    const nextVersion = (list[0]?.version ?? 0) + 1;
    list.unshift({ version: nextVersion, savedAt: Date.now(), note, content });
    map[skillId] = list.slice(0, 30);
    window.localStorage.setItem(HISTORY_KEY, JSON.stringify(map));
    return map[skillId]!;
  } catch {
    return [];
  }
}

export function readPendingSkillChanges(): PendingSkillChange[] {
  try {
    const raw = window.localStorage.getItem(PENDING_KEY);
    const arr = raw ? JSON.parse(raw) : [];
    return Array.isArray(arr) ? arr : [];
  } catch {
    return [];
  }
}

export async function loadHostSkillProposals(): Promise<PendingSkillChange[]> {
  if (!hasTauriInternals()) return [];
  try {
    const file = await invoke<HostProposalsFile>("agent_proposals_list", {
      conversationId: null,
    });
    const pending = (file?.proposals ?? []).filter(
      (p) => p.kind === "skill_change" && p.status === "pending",
    );
    return Promise.all(
      pending.map(async (p): Promise<PendingSkillChange> => {
        const payload = p.payload ?? {};
        const skillName = String(payload.name ?? p.title ?? "Skill").trim() || "Skill";
        const explicitSkillId =
          typeof payload.skillId === "string" && payload.skillId.trim()
            ? payload.skillId.trim()
            : "";
        let beforeContent = String(payload.beforeContent ?? payload.previousContent ?? "");
        if (!beforeContent && explicitSkillId) {
          beforeContent = await readSkillContent(explicitSkillId)
            .then((view) => view.content ?? "")
            .catch(() => "");
        }
        const rawInstructions = String(
          payload.instructions ?? payload.content ?? p.diffPreview ?? "",
        );
        const description = String(payload.description ?? p.summary ?? "").trim();
        const afterContent = rawInstructions.trim().startsWith("---")
          ? rawInstructions
          : description
            ? `---\nname: ${skillName}\ndescription: ${description}\n---\n\n${rawInstructions}`
            : rawInstructions;
        return {
          id: `host-proposal:${p.id}`,
          hostProposalId: p.id,
          skillId: explicitSkillId || `managed-skill:${skillName}`,
          skillName,
          source: "agent",
          authorLabel: p.botId ? `Bot (${p.botId})` : "Agent",
          summary: p.summary || p.title,
          beforeContent,
          afterContent,
          createdAt: Number(payload.createdAt) || Date.now(),
        };
      }),
    );
  } catch {
    return [];
  }
}

export async function loadAllPendingSkillChanges(): Promise<PendingSkillChange[]> {
  const local = readPendingSkillChanges();
  const host = await loadHostSkillProposals();
  const seenHostIds = new Set(host.map((item) => item.hostProposalId).filter(Boolean));
  const merged = [
    ...host,
    ...local.filter((item) => !item.hostProposalId || !seenHostIds.has(item.hostProposalId)),
  ];
  return merged;
}

export function queuePendingSkillChange(
  change: Omit<PendingSkillChange, "id" | "createdAt">,
): boolean {
  const mode = readSkillGovernanceMode();
  if (mode === "frozen" && change.source === "agent") {
    notify({ tone: "error", message: "Skill changes are frozen in Skill Store governance." });
    return false;
  }
  const list = readPendingSkillChanges().filter(
    (item) =>
      !(
        change.source === "repo" &&
        change.repoUrl &&
        item.source === "repo" &&
        item.repoUrl === change.repoUrl
      ),
  );
  const next: PendingSkillChange = {
    ...change,
    id: `skchg_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`,
    createdAt: Date.now(),
  };
  try {
    window.localStorage.setItem(PENDING_KEY, JSON.stringify([next, ...list].slice(0, 50)));
    window.dispatchEvent(new CustomEvent("misty:skill-pending-changed"));
  } catch {}
  return true;
}

export function removePendingSkillChange(id: string): PendingSkillChange[] {
  const next = readPendingSkillChanges().filter((item) => item.id !== id);
  try {
    window.localStorage.setItem(PENDING_KEY, JSON.stringify(next));
    window.dispatchEvent(new CustomEvent("misty:skill-pending-changed"));
  } catch {}
  return next;
}

export function readFollowedSkillRepos(): Record<
  string,
  { followed: boolean; lastCheckedAt?: number; lastCommit?: string }
> {
  try {
    const raw = window.localStorage.getItem(FOLLOWED_REPOS_KEY);
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
}

export function setFollowedSkillRepo(url: string, followed: boolean, lastCommit?: string) {
  const map = readFollowedSkillRepos();
  map[url] = {
    followed,
    lastCheckedAt: Date.now(),
    lastCommit: lastCommit ?? map[url]?.lastCommit,
  };
  try {
    window.localStorage.setItem(FOLLOWED_REPOS_KEY, JSON.stringify(map));
  } catch {}
}

export function buildSimpleLineDiff(before: string, after: string): string {
  const a = before.split("\n");
  const b = after.split("\n");
  const out: string[] = [];
  const max = Math.max(a.length, b.length);
  for (let i = 0; i < max; i++) {
    if (a[i] === b[i]) {
      if (a[i] !== undefined) out.push(`  ${a[i]}`);
    } else {
      if (a[i] !== undefined) out.push(`- ${a[i]}`);
      if (b[i] !== undefined) out.push(`+ ${b[i]}`);
    }
  }
  return out.join("\n");
}
