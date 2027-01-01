import type { BotApprovalQuestion } from "@misty/agent-kit/bots/botJobTypes";
import type { TrustedDeviceRecord } from "@misty/core/devices/deviceTrustTypes";
import { expect, it } from "vitest";
import {
  availableAgentsOnComputer,
  changeAgentFollowUp,
  chosenEngineOfQuestion,
  isStartAgentQuestion,
} from "./agentChoice";

const question = (overrides: Partial<BotApprovalQuestion> = {}): BotApprovalQuestion => ({
  id: "q_1",
  bot_id: "bot_1",
  job_id: "job_1",
  run_id: "run_1",
  session_id: "sess_1",
  page: "my_work",
  rule: "start_agents",
  space_id: "",
  from: [],
  kind: "approval",
  action: "agents.start",
  summary: "Start 1 agent?",
  details: {},
  taint_sources: [],
  audience: "owneronly",
  target_version: 1,
  state: "pending",
  answered_by_device_id: "",
  expires_at: "2026-12-27T12:00:00Z",
  created_at: "2026-12-27T11:00:00Z",
  answered_at: null,
  ...overrides,
});

it("detects start-agent questions and extracts the chosen engine from tasks or HelperPlan details", () => {
  expect(isStartAgentQuestion(question({ action: "agents.start" }))).toBe(true);
  expect(isStartAgentQuestion(question({ action: "helpers.start" }))).toBe(true);
  expect(isStartAgentQuestion(question({ action: "files.write" }))).toBe(false);

  expect(chosenEngineOfQuestion(question({ details: { tasks: [{ agent: "codex", task: "Fix tests" }] } }))).toBe("codex");
  expect(chosenEngineOfQuestion(question({ action: "helpers.start", details: { "Claude Code": "Fix tests" } }))).toBe("claude");
  expect(chosenEngineOfQuestion(question({ action: "helpers.start", details: { "Codex 2": "Check build" } }))).toBe("codex");
});

it("lists signed-in chat agents on the Bot's computer plus the current choice", () => {
  const device = {
    capabilities: {
      providers: {
        claude: { installed: true, signed_in: true },
        codex: { installed: true, signed_in: true },
        gemini: { installed: true, signed_in: false },
        grok: { installed: false, signed_in: false },
      },
    },
  } as unknown as Pick<TrustedDeviceRecord, "capabilities">;

  expect(availableAgentsOnComputer(device, "claude").map((item) => item.id)).toEqual(["claude", "codex"]);
  expect(availableAgentsOnComputer(device, "gemini").map((item) => item.id)).toEqual(["claude", "codex", "gemini"]);
});

it("formats a clear follow-up instruction when switching agents", () => {
  expect(changeAgentFollowUp("codex", { previousEngineId: "claude" })).toBe(
    "Use Codex instead of Claude Code for this task.",
  );
  expect(changeAgentFollowUp("claude", { title: "Fix cart", previousEngineId: "codex" })).toBe(
    'For "Fix cart", use Claude Code instead of Codex.',
  );
});
