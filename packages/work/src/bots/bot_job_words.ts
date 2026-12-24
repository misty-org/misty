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

export function formatDurationSeconds(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "0s";
  if (seconds < 60) return `${Math.round(seconds)}s`;
  const mins = Math.floor(seconds / 60);
  const secs = Math.round(seconds % 60);
  return secs > 0 ? `${mins}m ${secs}s` : `${mins}m`;
}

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
  if (fact.kind === "refused") return { label: "Refused", tone: "amber" };
  if (fact.kind === "skipped") return { label: "Skipped" };
  return { label: fact.kind.replace(/_/g, " ") };
}
