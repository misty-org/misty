import type { BotJobRecord, BotRecordedFact } from "./bot_job_types";

const POSITIVE_TEST_CLAIM =
  /\b(?:all\s+tests?\s+pass(?:ed|ing)?|tests?\s+pass(?:ed)?|build\s+green)\b/i;

/** Says when a report claims more than Misty recorded. */
export function detectProofMismatch(job: BotJobRecord): string | null {
  const report = job.report;
  if (!report) return null;
  if (report.proof_mismatch?.trim()) return report.proof_mismatch.trim();
  const facts = report.proof.length > 0 ? report.proof : job.recorded_facts;
  const lastTest = [...facts].reverse().find((fact) => fact.kind === "test");
  if (!lastTest) return null;
  const failed =
    lastTest.passed === false ||
    (typeof lastTest.exit_code === "number" && lastTest.exit_code !== 0);
  if (failed && POSITIVE_TEST_CLAIM.test(report.done)) {
    return `Report claims tests passed, but Misty recorded exit code ${lastTest.exit_code ?? "non-zero"} on the last test run.`;
  }
  return null;
}

/** Said when the check at the end of a job couldn't be made. */
export const UNCHECKED_LINE = "Misty couldn't compare this answer with what it recorded.";

export function formatDurationSeconds(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0s";
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const mins = Math.floor(seconds / 60);
  const secs = Math.round(seconds % 60);
  return secs > 0 ? `${mins}m ${secs}s` : `${mins}m`;
}

const factWords: Partial<Record<BotRecordedFact["kind"], string>> = {
  page_open: "Opened",
  task_write: "Task",
  calendar_write: "Calendar",
  git_diff: "Change",
  bot_proposal: "New Bot",
  bot_changed: "Changed",
  sign_in: "Sign-in",
  action: "Done",
};

/** How a recorded fact went, in a word or two. */
export function factBadge(fact: BotRecordedFact): {
  label: string;
  tone?: "green" | "red" | "amber" | "blue";
} {
  if (fact.kind === "test" || fact.kind === "command") {
    if (fact.passed === false || (typeof fact.exit_code === "number" && fact.exit_code !== 0)) {
      return {
        label: typeof fact.exit_code === "number" ? `Exit ${fact.exit_code}` : "Failed",
        tone: "red",
      };
    }
    if (fact.passed === true || fact.exit_code === 0) {
      return { label: "Passed", tone: "green" };
    }
  }
  if (fact.kind === "unanswered") return { label: "May have happened", tone: "amber" };
  if (fact.kind === "refused") return { label: "Refused", tone: "amber" };
  if (fact.kind === "skipped") return { label: "Skipped" };
  return { label: factWords[fact.kind] ?? fact.kind.replace(/_/g, " ") };
}
