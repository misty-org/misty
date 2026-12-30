import type { BuiltInSlashCommand } from "./slash_commands";

export type WorkflowSkillId =
  | "brief"
  | "flows"
  | "tech-plan"
  | "plan-to-tickets"
  | "batch-tickets"
  | "autobuild"
  | "review"
  | "walkthrough"
  | "debate"
  | "tidy-worktrees";

export interface WorkflowSkillSpec {
  id: WorkflowSkillId;
  name: string;
  description: string;
  argumentHint: string;
  buildPrompt(args: string, ctx: WorkflowSkillContext): string;
}

export interface WorkflowSkillContext {
  spaceId?: string | null;
  folderPath?: string | null;
  branch?: string | null;
  artifactId?: string | null;
  artifactTitle?: string | null;
}

function spaceHint(ctx: WorkflowSkillContext): string {
  return ctx.spaceId
    ? `Active Space ID: ${ctx.spaceId}.`
    : "If no Space ID is given, list Spaces via spaces_list or save locally.";
}

export const WORKFLOW_SKILLS: readonly WorkflowSkillSpec[] = [
  {
    id: "brief",
    name: "brief",
    description: "Interview you and write a typed Project Brief artifact",
    argumentHint: "[topic or feature]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /brief planning workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        "1. Ask 3–5 concise, high-signal interview questions about the problem, target users, non-goals, constraints, and success metrics (wait for answers if key details are missing).",
        '2. Once answered (or if enough context was supplied), create a typed Space Library document via notebook_create with docType="brief" covering: Overview, Problem Statement, Target Users, Goals & Non-Goals, Constraints, and Success Criteria.',
        "3. Share the created artifact ID and summarize next steps (suggesting /flows or /tech-plan).",
      ].join("\n"),
  },
  {
    id: "flows",
    name: "flows",
    description: "Interview you and write User Stories & Flows with diagrams",
    argumentHint: "[brief or feature]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /flows planning workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        "1. Inspect any referenced Brief artifact (notebook_read) and ask targeted clarifying questions on entry points, permissions, empty/error states, and mobile vs desktop behavior.",
        '2. Write a typed Space Library document via notebook_create with docType="story" containing: Actors, Happy-Path Journeys, Mermaid sequence/flow diagrams (```mermaid), wireframe sketches (```wireframe) where helpful, and Edge Cases / Recovery.',
        "3. Optionally draw a visual board + play-through flow using canvas_draw if visual flows help.",
      ].join("\n"),
  },
  {
    id: "tech-plan",
    name: "tech-plan",
    description: "Explore the repo and write a typed Technical Plan artifact",
    argumentHint: "[spec or feature]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /tech-plan workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        ctx.folderPath ? `Repository path: ${ctx.folderPath}.` : "",
        "1. Read the relevant codebase files and any Brief/Story artifacts first.",
        "2. Ask concise clarifying questions on architecture trade-offs if needed.",
        '3. Create a typed Space Library document via notebook_create with docType="plan" covering: Architecture, Schema & API Changes, File-by-File Plan, Security & Edge Cases, Verification Plan, and Rollout.',
        "4. Offer to run /plan-to-tickets once approved.",
      ]
        .filter(Boolean)
        .join("\n"),
  },
  {
    id: "plan-to-tickets",
    name: "plan-to-tickets",
    description: "Split a plan or spec into linked Space Tasks and Ticket docs",
    argumentHint: "[plan artifact ID or title]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /plan-to-tickets workflow${args ? ` on: ${args}` : ""}.`,
        spaceHint(ctx),
        ctx.artifactId
          ? `Source artifact: ${ctx.artifactId} (${ctx.artifactTitle ?? "plan"}).`
          : "",
        "1. Read the source plan/spec artifact (notebook_read) and existing Space teams/tasks (teams_list, teams_task_list).",
        "2. Break the plan into atomic, independently verifiable tickets with clear dependencies (blocks / blocked_by).",
        '3. Create each ticket via teams_task_create, link dependencies via teams_task_relation_add, and attach a typed docType="ticket" artifact linked to each taskId (notebook_create with docType="ticket", taskId=...) where detailed implementation notes are needed.',
        "4. Update the source plan document (notebook_write) with a linked Tickets section listing every created task key and keeping scope changes in sync.",
      ]
        .filter(Boolean)
        .join("\n"),
  },
  {
    id: "batch-tickets",
    name: "batch-tickets",
    description: "Execute Space tasks in dependency batches with per-batch review gates",
    argumentHint: "[project, label, or task keys]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /batch-tickets dependency-batch workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        "1. Load target open Space tasks via teams_task_list and inspect their blocks/blocked_by relations via teams_task_get.",
        "2. Group tasks into topological batches so tasks in the same batch have no mutual dependencies or overlapping files.",
        "3. Create a coordinator run (orchestration_run-create) and queue tasks with dependencies (orchestration_task-create).",
        "4. Dispatch one worker per task in Batch 1 (orchestration_dispatch with isolated worktrees where appropriate). Wait for all workers in the batch to settle.",
        "5. Review the batch output and open a decision gate (orchestration_gate-create) summarizing diffs, checks, and risks before proceeding to the next batch.",
      ].join("\n"),
  },
  {
    id: "autobuild",
    name: "autobuild",
    description: "Build, grade against a rubric, and repeat until all criteria pass",
    argumentHint: "[spec or goal]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /autobuild builder-evaluator loop${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        "1. Establish a clear, testable grading rubric (numbered Pass/Fail criteria covering functionality, edge cases, types, and UI polish). Save or update the rubric in a Spec/Plan document if working in a Space.",
        "2. Builder phase: implement the required changes cleanly without stubs or placeholders.",
        "3. Evaluator phase: launch an independent review/evaluator check (via orchestration_worker-start or strict self-audit) that grades EVERY rubric item PASS or FAIL with concrete file:line evidence.",
        "4. If any criterion FAILS, fix all failing criteria and repeat the evaluator pass (up to 5 iterations) until every rubric item passes or the cap is reached, then report the final rubric scorecard.",
      ].join("\n"),
  },
  {
    id: "review",
    name: "review",
    description: "Review code diffs or a Library document and save a Review artifact",
    argumentHint: "[branch, file, or artifact ID]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /review workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        ctx.artifactId
          ? `Target document artifact: ${ctx.artifactId} (${ctx.artifactTitle ?? "document"}).`
          : "",
        ctx.folderPath ? `Repository path: ${ctx.folderPath}.` : "",
        "1. If reviewing a document, read it via notebook_read (and comments via library_comments_list). If reviewing code, inspect git diff / changed files directly.",
        "2. Audit correctness, edge cases, security/privacy rules, clarity, and maintainability.",
        '3. Save a permanent typed Review artifact via notebook_create with docType="review" (linked to taskId/parentArtifactId if applicable) containing: Verdict, Critical Issues, Suggestions, and Verified Strengths.',
        "4. Present a concise summary with the saved Review artifact link.",
      ]
        .filter(Boolean)
        .join("\n"),
  },
  {
    id: "walkthrough",
    name: "walkthrough",
    description: "Write a guided Walkthrough artifact explaining code changes",
    argumentHint: "[branch, PR, or commit range]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /walkthrough workflow${args ? ` for: ${args}` : ""}.`,
        spaceHint(ctx),
        ctx.folderPath ? `Repository path: ${ctx.folderPath}.` : "",
        ctx.branch ? `Branch: ${ctx.branch}.` : "",
        "1. Inspect the working tree diff and/or branch commits (git status, git diff, git log).",
        "2. Group changes logically by user-visible behavior and architecture layer rather than alphabetical filenames.",
        '3. Save a typed Space Library artifact via notebook_create with docType="walkthrough" containing: High-Level Summary, Architecture Flow (include a ```mermaid diagram if helpful), Step-by-Step File Tour with exact symbols/line links, Risk & Edge-Case Callouts, and Manual Verification Checklist.',
        "4. Share the walkthrough artifact and highlight the key files to inspect first.",
      ]
        .filter(Boolean)
        .join("\n"),
  },
  {
    id: "debate",
    name: "debate",
    description: "Have several agents debate a question and synthesize a verdict",
    argumentHint: "<question or design decision>",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /debate multi-agent decision workflow${args ? ` on: ${args}` : ""}.`,
        spaceHint(ctx),
        "1. Frame the decision cleanly into 2–3 distinct competing positions (e.g., Option A vs Option B, or Architect vs Pragmatist vs Security Reviewer).",
        "2. Start independent child agents (agents_start or orchestration_worker-start) — using distinct available engines/perspectives when possible — so each argues its assigned position with concrete evidence from the codebase.",
        "3. Run one rebuttal round where each side challenges the strongest counter-arguments.",
        '4. Synthesize a structured Verdict report (Positions, Key Trade-offs, Rebuttals, Recommendation, and Reversal Conditions) and save it via notebook_create with docType="review" if a Space is active.',
      ].join("\n"),
  },
  {
    id: "tidy-worktrees",
    name: "tidy-worktrees",
    description: "Audit old git worktrees across Build threads and propose safe cleanup",
    argumentHint: "[repo path]",
    buildPrompt: (args, ctx) =>
      [
        `Run the Misty /tidy-worktrees audit workflow${args ? ` for: ${args}` : ""}.`,
        ctx.folderPath ? `Repository path: ${ctx.folderPath}.` : "",
        "1. List every git worktree (worktree_list) and inspect each one's git status, branch merge state, unpushed commits, and PR status (worktree_status).",
        "2. Classify every worktree into: Safe to remove (merged & clean), Needs attention (uncommitted or unpushed changes), or Active / keep.",
        "3. Present a clear cleanup table with branch, path, status, and recommendation. Ask the owner to confirm before running worktree_remove on any worktree — NEVER delete dirty or unpushed worktrees without explicit approval.",
      ]
        .filter(Boolean)
        .join("\n"),
  },
];

export const WORKFLOW_SKILL_MAP: Record<string, WorkflowSkillSpec> = Object.fromEntries(
  WORKFLOW_SKILLS.map((skill) => [skill.id, skill]),
);

export const WORKFLOW_BUILT_IN_SLASH_COMMANDS: readonly BuiltInSlashCommand[] = WORKFLOW_SKILLS.map(
  (skill) => ({
    name: skill.name,
    description: skill.description,
    insert: `/${skill.name} `,
    promptStartOnly: true,
  }),
);

export function parseWorkflowSkillCommand(
  text: string,
): { skill: WorkflowSkillSpec; args: string } | null {
  const match = /^\s*[/$]([a-z0-9-]+)(?:\s+([\s\S]*))?$/i.exec(text);
  if (!match) return null;
  const skill = WORKFLOW_SKILL_MAP[match[1]!.toLowerCase()];
  if (!skill) return null;
  return { skill, args: (match[2] ?? "").trim() };
}

export function expandWorkflowSkillPrompt(text: string, ctx: WorkflowSkillContext): string {
  const parsed = parseWorkflowSkillCommand(text);
  if (!parsed) return text;
  return parsed.skill.buildPrompt(parsed.args, ctx);
}
