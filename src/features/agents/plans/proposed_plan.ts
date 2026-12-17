// Adapted from T3 Code, apps/web/src/proposedPlan.ts and packages/shared/src/path.ts at 3230a8a3. MIT © 2026 T3 Tools Inc.
import type { AgentPlanPayload } from "./plan_types";
import {
  displayedPlanMarkdown,
  planCodeFenceOpenAfterLine,
  proposedPlanTitle,
  proposedPlanTitleMarkdown,
} from "./proposed_plan_text";

export function buildCollapsedProposedPlanPreviewMarkdown(
  planMarkdown: string,
  options?: {
    maxLines?: number;
  },
): string {
  const maxLines = options?.maxLines ?? 8;
  const { markdown, separatorLine } = displayedPlanMarkdown(planMarkdown);
  const lines = markdown.split(/\r?\n/);
  const previewLines: string[] = [];
  let visibleLineCount = 0;
  let hasMoreContent = false;

  for (const [index, line] of lines.entries()) {
    const isVisibleLine = index !== separatorLine && line.trim().length > 0;
    if (isVisibleLine && visibleLineCount >= maxLines) {
      hasMoreContent = true;
      break;
    }
    previewLines.push(line);
    if (isVisibleLine) {
      visibleLineCount += 1;
    }
  }

  while (previewLines.length > 0 && previewLines.at(-1)?.trim().length === 0) {
    previewLines.pop();
  }

  if (previewLines.length === 0) {
    return proposedPlanTitleMarkdown(planMarkdown) ?? "Plan preview unavailable.";
  }

  if (hasMoreContent) {
    const closingFence = planCodeFenceOpenAfterLine(markdown, previewLines.length - 1);
    if (closingFence !== null) {
      previewLines.push(closingFence);
    }
    previewLines.push("", "...");
  }

  return previewLines.join("\n");
}

// Latin letters NFKD leaves whole (ł, ø, ß) or splits with a spacing mark (Ŀ, ŉ).
const LATIN_FOLDS: Record<string, string> = {
  Ŀ: "L",
  ŀ: "l",
  ŉ: "n",
  Đ: "D",
  đ: "d",
  Ð: "D",
  ð: "d",
  ß: "ss",
  ẞ: "SS",
  Ł: "L",
  ł: "l",
  Ø: "O",
  ø: "o",
  Æ: "AE",
  æ: "ae",
  Œ: "OE",
  œ: "oe",
  Þ: "TH",
  þ: "th",
  Ħ: "H",
  ħ: "h",
  ı: "i",
  ĸ: "q",
  Ŋ: "N",
  ŋ: "n",
  Ŧ: "T",
  ŧ: "t",
};
const LATIN_FOLD_PATTERN = new RegExp(`[${Object.keys(LATIN_FOLDS).join("")}]`, "g");

/** Folds accented Latin letters to ASCII ("tìm" -> "tim"); other scripts pass through. */
function foldLatinDiacritics(text: string): string {
  return text
    .replace(LATIN_FOLD_PATTERN, (letter) => LATIN_FOLDS[letter] ?? letter)
    .normalize("NFKD")
    .replace(/[\u0300-\u036f]/g, "");
}

/** Lowercases and folds accented Latin letters, leaving marks on other scripts intact. */
function foldSearchText(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFC")
    .replace(/\p{Script=Latin}\p{M}*/gu, (letter) => foldLatinDiacritics(letter));
}

// Leaves room for ".md" and a browser's " (1)" within a 255-byte file name limit.
const MAX_PLAN_FILE_SEGMENT_BYTES = 240;

function truncateUtf8(input: string, maxBytes: number): string {
  let bytes = 0;
  let end = 0;
  for (const char of input) {
    const codePoint = char.codePointAt(0) ?? 0;
    bytes += codePoint < 0x80 ? 1 : codePoint < 0x800 ? 2 : codePoint < 0x10000 ? 3 : 4;
    if (bytes > maxBytes) break;
    end += char.length;
  }
  return input.slice(0, end);
}

function sanitizePlanFileSegment(input: string): string {
  const slug = foldSearchText(input)
    .replace(/[`'".,!?()[\]{}\p{Cf}\p{Me}\p{Variation_Selector}]+/gu, "")
    .replace(/[^\p{L}\p{M}\p{N}]+/gu, "-")
    .replace(/^-+/, "");
  const sanitized = truncateUtf8(slug, MAX_PLAN_FILE_SEGMENT_BYTES).replace(/-+$/, "");
  return sanitized.length > 0 ? sanitized : "plan";
}

export function buildProposedPlanMarkdownFilename(planMarkdown: string): string {
  const title = proposedPlanTitle(planMarkdown);
  return `${sanitizePlanFileSegment(title ?? "plan")}.md`;
}

export function normalizePlanMarkdownForExport(planMarkdown: string): string {
  return `${planMarkdown.trimEnd()}\n`;
}

export function downloadPlanAsTextFile(filename: string, contents: string): void {
  const blob = new Blob([contents], { type: "text/markdown;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.click();
  window.setTimeout(() => {
    URL.revokeObjectURL(url);
  }, 0);
}

export function structuredPlanMarkdown(plan: AgentPlanPayload) {
  const bullets = (heading: string, items: string[] | null) =>
    items?.length
      ? ["## " + heading, items.map((item) => "- " + item).join("\n")].join("\n\n")
      : "";
  return [
    "# " + plan.title,
    plan.summary,
    ...plan.steps.map((step, index) =>
      [
        "## " + (index + 1) + ". " + step.title,
        "Risk: " + step.risk,
        step.tools?.length ? "Tools: " + step.tools.join(", ") : "",
        step.detail,
      ]
        .filter(Boolean)
        .join("\n\n"),
    ),
    bullets("Assumptions", plan.assumptions),
    bullets("Done when", plan.successCriteria),
  ]
    .filter(Boolean)
    .join("\n\n");
}

export function exportPlan(markdown: string) {
  downloadPlanAsTextFile(
    buildProposedPlanMarkdownFilename(markdown),
    normalizePlanMarkdownForExport(markdown),
  );
}
