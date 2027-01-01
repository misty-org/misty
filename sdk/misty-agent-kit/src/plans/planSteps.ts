import type { List } from "mdast";
import remarkParse from "remark-parse";
import { unified } from "unified";

/** One step of a plan: its line in the list, and what is written under it. */
export interface PlanStep {
  title: string;
  detail: string;
}

/** A plan split where its steps are, so they can change while the rest stays as the agent wrote it. */
export interface PlanSteps {
  before: string;
  steps: PlanStep[];
  after: string;
  /** The number the first step has. Left out for steps without numbers. */
  start?: number;
}

export const MOST_PLAN_STEPS = 12;
export const PLAN_STEP_TITLE = 120;
export const PLAN_STEP_DETAIL = 4000;

const parser = unified().use(remarkParse).freeze();
const marker = /^(?:\d+[.)]|[-*+])[ \t]+(?:\[[ xX]\][ \t]+)?/;

/** The steps of a plan, or null when it has no list of them. A numbered list counts before a longer one without numbers. */
export function planSteps(markdown: string): PlanSteps | null {
  const source = markdown.replace(/\r\n?/g, "\n");
  const lists = parser
    .parse(source)
    .children.filter((node): node is List => node.type === "list" && node.children.length > 1);
  const longest = (some: List[]) =>
    some.reduce<List | undefined>(
      (best, list) => (best && best.children.length >= list.children.length ? best : list),
      undefined,
    );
  const list = longest(lists.filter((item) => item.ordered)) ?? longest(lists);
  if (!list?.position) return null;
  return {
    before: source.slice(0, list.position.start.offset),
    steps: list.children.map((item) => {
      const text = source.slice(item.position?.start.offset, item.position?.end.offset);
      const [first = "", ...rest] = text.split("\n");
      return {
        title: first.replace(marker, "").trim(),
        detail: outdent(rest).trim(),
      };
    }),
    after: source.slice(list.position.end.offset),
    ...(list.ordered ? { start: list.start ?? 1 } : {}),
  };
}

/** Takes away the indent the lines share, which only kept them inside their step. */
function outdent(lines: string[]) {
  const indents = lines
    .filter((line) => line.trim())
    .map((line) => line.length - line.trimStart().length);
  const shared = indents.length ? Math.min(...indents) : 0;
  return lines.map((line) => line.slice(shared)).join("\n");
}

/** The plan again, with these steps in place of its own. */
export function withPlanSteps(
  { before, after, start }: PlanSteps,
  steps: readonly PlanStep[],
): string {
  const lines = steps.map(({ title, detail }, index) => {
    const mark = start === undefined ? "- " : `${start + index}. `;
    const under = detail
      .trim()
      .split("\n")
      .map((line) => (line.trim() ? " ".repeat(mark.length) + line : ""))
      .join("\n");
    return mark + title.trim() + (under ? "\n" + under : "");
  });
  return before + lines.join("\n") + after;
}

/** What the agent is told when the person changed its plan. It answers with the plan to approve. */
export const editedPlanNote = (markdown: string) =>
  `I changed the plan. Use this version, and show it to me again to approve:\n\n${markdown.trim()}`;
