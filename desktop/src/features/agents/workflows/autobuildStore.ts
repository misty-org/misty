import { create } from "zustand";

export type CriterionStatus = "pending" | "pass" | "fail";

export interface RubricCriterion {
  id: string;
  label: string;
  status: CriterionStatus;
  note?: string;
}

export interface AutobuildIteration {
  round: number;
  at: string;
  passed: number;
  total: number;
  summary: string;
}

export interface AutobuildRun {
  id: string;
  conversationId: string;
  title: string;
  spec: string;
  maxIterations: number;
  evaluatorEngine?: string;
  criteria: RubricCriterion[];
  iterations: AutobuildIteration[];
  updatedAt: string;
}

const STORAGE_KEY = "misty.autobuild.runs.v1";

function loadRuns(): Record<string, AutobuildRun> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, AutobuildRun>;
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function persistRuns(runs: Record<string, AutobuildRun>) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(runs));
  } catch {
    // ignore storage errors
  }
}

interface AutobuildState {
  runsByConversation: Record<string, AutobuildRun>;
  saveRun(run: AutobuildRun): void;
  setCriterionStatus(
    conversationId: string,
    criterionId: string,
    status: CriterionStatus,
    note?: string,
  ): void;
  recordIteration(conversationId: string, summary: string): void;
  removeRun(conversationId: string): void;
}

export const useAutobuildStore = create<AutobuildState>((set) => ({
  runsByConversation: loadRuns(),
  saveRun: (run) =>
    set((state) => {
      const next = {
        ...state.runsByConversation,
        [run.conversationId]: { ...run, updatedAt: new Date().toISOString() },
      };
      persistRuns(next);
      return { runsByConversation: next };
    }),
  setCriterionStatus: (conversationId, criterionId, status, note) =>
    set((state) => {
      const existing = state.runsByConversation[conversationId];
      if (!existing) return state;
      const updated: AutobuildRun = {
        ...existing,
        criteria: existing.criteria.map((c) =>
          c.id === criterionId ? { ...c, status, ...(note !== undefined ? { note } : {}) } : c,
        ),
        updatedAt: new Date().toISOString(),
      };
      const next = { ...state.runsByConversation, [conversationId]: updated };
      persistRuns(next);
      return { runsByConversation: next };
    }),
  recordIteration: (conversationId, summary) =>
    set((state) => {
      const existing = state.runsByConversation[conversationId];
      if (!existing) return state;
      const passed = existing.criteria.filter((c) => c.status === "pass").length;
      const round = existing.iterations.length + 1;
      const updated: AutobuildRun = {
        ...existing,
        iterations: [
          ...existing.iterations,
          {
            round,
            at: new Date().toISOString(),
            passed,
            total: existing.criteria.length,
            summary,
          },
        ],
        updatedAt: new Date().toISOString(),
      };
      const next = { ...state.runsByConversation, [conversationId]: updated };
      persistRuns(next);
      return { runsByConversation: next };
    }),
  removeRun: (conversationId) =>
    set((state) => {
      const next = { ...state.runsByConversation };
      delete next[conversationId];
      persistRuns(next);
      return { runsByConversation: next };
    }),
}));

export function buildAutobuildLoopPrompt(run: AutobuildRun, spaceId?: string | null): string {
  const round = run.iterations.length + 1;
  const rubricLines = run.criteria
    .map(
      (c, i) =>
        `${i + 1}. [${c.status.toUpperCase()}] ${c.label}${c.note ? ` (note: ${c.note})` : ""}`,
    )
    .join("\n");
  return [
    `Run Autobuild loop — "${run.title}" (iteration ${round} of max ${run.maxIterations}).`,
    spaceId ? `Space ID: ${spaceId}.` : "",
    run.evaluatorEngine ? `Preferred evaluator engine: ${run.evaluatorEngine}.` : "",
    "",
    "### Specification / Goal",
    run.spec.trim() || "(Use the current conversation context)",
    "",
    "### Grading Rubric (every item must PASS)",
    rubricLines,
    "",
    "### Loop Protocol",
    "1. **Builder pass**: Implement or refine the work to satisfy every pending or failing criterion.",
    "2. **Evaluator pass**: Independently grade EVERY criterion PASS or FAIL with concrete file:line or runtime evidence (use orchestration_worker-start or agents_start for an independent evaluator if available).",
    `3. **Repeat**: If any criterion fails and iteration < ${run.maxIterations}, fix all failures and re-grade until every criterion passes or the iteration cap (${run.maxIterations}) is reached.`,
    "4. Finish with a structured rubric scorecard listing PASS/FAIL per item.",
  ]
    .filter((line) => line !== undefined)
    .join("\n");
}
