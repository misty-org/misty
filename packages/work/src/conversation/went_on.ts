/** Why a chat went on without its owner, and what was reported to it. */
export interface WentOn {
  /** Such as "An agent finished". */
  why: string;
  reports: { id: string; title: string; text: string }[];
}

const opening = "[WAKE EVENTS";
const report = /<agent_report id="([^"]*)" kind="([^"]*)"[^>]*>\n([\s\S]*?)\n<\/agent_report>/g;

const reasons: Record<string, (count: number) => string> = {
  agent_finished: (count) => (count === 1 ? "An agent finished" : `${count} agents finished`),
  agent_stuck: (count) => (count === 1 ? "An agent got stuck" : `${count} agents got stuck`),
  bot_answered: (count) => (count === 1 ? "A Bot answered" : `${count} Bots answered`),
  script_changed: (count) =>
    count === 1 ? "An automation found a change" : `Automations found ${count} changes`,
  question_answered: (count) =>
    count === 1 ? "You answered a question" : `You answered ${count} questions`,
};
const unknownReason = "The chat went on by itself";

/** Whether the background program wrote this prompt. Only ask it about a conversation nobody else can write in. */
export const isWakePrompt = (prompt: string) => prompt.startsWith(opening);

/** Reads one value of the facts. Long facts are cut off, so they aren't always whole JSON. */
function fact(facts: string, name: string): string {
  const found = new RegExp(`"${name}"\\s*:\\s*"((?:[^"\\\\]|\\\\.)*)`).exec(facts)?.[1] ?? "";
  try {
    return String(JSON.parse(`"${found}"`)).trim();
  } catch {
    return found.trim();
  }
}

function firstFact(facts: string, names: readonly string[]): string {
  for (const name of names) {
    const value = fact(facts, name);
    if (value) return value;
  }
  return "";
}

/** Reads the prompt of a turn that nobody typed. */
export function wentOn(prompt: string): WentOn {
  const counts = new Map<string, number>();
  const reports = [...prompt.matchAll(report)].map(([, id = "", kind = "", facts = ""]) => {
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
    return {
      id,
      title: firstFact(facts, ["title", "automation_name"]) || reasons[kind]?.(1) || unknownReason,
      text: firstFact(facts, ["summary", "changed_excerpt", "note"]),
    };
  });
  const said = [...counts].flatMap(([kind, count]) => reasons[kind]?.(count) ?? []);
  const [first = unknownReason, ...rest] = said;
  return {
    why: [first, ...rest.map((words) => words[0]!.toLowerCase() + words.slice(1))].join(", "),
    reports,
  };
}
