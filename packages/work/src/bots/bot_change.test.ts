import { describe, expect, it } from "vitest";
import { changeSize, commandLockWarning, testResultOf } from "./bot_change";
import type { BotJobChange, BotJobRecord, BotRecordedFact } from "./bot_job_types";
import { factsWith } from "./bot_job_types";

const fact = (kind: BotRecordedFact["kind"], more: Partial<BotRecordedFact> = {}) => ({
  at: "2026-12-26T01:00:00Z",
  kind,
  summary: kind,
  ...more,
});
const job = (recorded_facts: BotRecordedFact[], proof?: BotRecordedFact[]) =>
  ({ recorded_facts, report: proof ? { proof } : null }) as unknown as BotJobRecord;

describe("how a job's tests went", () => {
  it("goes by the last run Misty recorded", () => {
    const failed = fact("test", { exit_code: 1 });
    const passed = fact("test", { exit_code: 0, passed: true });
    expect(testResultOf(job([]))).toEqual({ label: "Tests not run" });
    expect(testResultOf(job([failed, passed]))).toEqual({ label: "Tests passed", tone: "green" });
    expect(testResultOf(job([passed, failed]))).toEqual({
      label: "Tests failed (exit 1)",
      tone: "red",
    });
  });

  it("takes the report over what was recorded so far", () => {
    const live = [fact("test", { exit_code: 1 })];
    expect(testResultOf(job(live, [fact("test", { exit_code: 0 })])).tone).toBe("green");
  });
});

it("says when a command can't run inside the lock, and only when it failed", () => {
  const docker = { summary: "docker compose up" };
  expect(commandLockWarning(job([fact("command", { ...docker, exit_code: 1 })]))).toContain(
    "An agent can run it instead",
  );
  expect(commandLockWarning(job([fact("command", { ...docker, exit_code: 0 })]))).toBeNull();
});

it("says how large a change is", () => {
  const change = { files_total: 1, additions: 20, deletions: 4 } as BotJobChange;
  expect(changeSize(change)).toBe("1 file, +20 −4");
  expect(changeSize({ ...change, files_total: 3 })).toBe("3 files, +20 −4");
});

it("gives a card only facts that carry something to show", () => {
  const schedule = { automation_id: "a1", name: "Morning" };
  const facts = [
    fact("schedule", { data: schedule }),
    fact("schedule"),
    fact("agent", { data: {} }),
  ];
  expect(factsWith(facts, "schedule").map((item) => item.data)).toEqual([schedule]);
});
