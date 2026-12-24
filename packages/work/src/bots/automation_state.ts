import type { BotAutomationRecord } from "./bot_automation_types";

/** Its computer missed the time it should have run at. The work waits there. */
export function isWaitingLate(automation: BotAutomationRecord): boolean {
  if (!automation.enabled || !automation.late_after) return false;
  const parsed = Date.parse(automation.late_after);
  return Number.isFinite(parsed) && parsed <= Date.now();
}

/** A script runs only after its owner signed exactly that script. */
export function needsScriptApproval(automation: BotAutomationRecord): boolean {
  if (automation.pending_script_sha256) return true;
  if (
    automation.script_text.trim() &&
    automation.script_sha256 !== automation.script_approved_sha256
  ) {
    return true;
  }
  return false;
}

/** Misty pauses an automation after five failures in a row. */
export const pausedByFailures = (automation: BotAutomationRecord) =>
  automation.consecutive_failures >= 5 && !automation.enabled;
