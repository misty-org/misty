import { expect, it } from "vitest";
import {
  buildCollapsedProposedPlanPreviewMarkdown,
  buildProposedPlanMarkdownFilename,
  normalizePlanMarkdownForExport,
  structuredPlanMarkdown,
} from "./proposed_plan";
import { proposedPlanTitle } from "./proposed_plan_text";

it("recognizes real headings outside fenced code, including underlined titles", () => {
  expect(proposedPlanTitle("~~~\n# not a title\n~~~\n\nRésumé &amp; Tests\n===\n")).toBe(
    "Résumé & Tests",
  );
  expect(buildProposedPlanMarkdownFilename("# ../../Résumé &amp; Tests")).toBe("resume-tests.md");
  expect(buildProposedPlanMarkdownFilename("# " + "大".repeat(100))).toBe("大".repeat(80) + ".md");
});

it("previews a long plan without duplicating its title or leaving a code fence open", () => {
  const plan = "# Ship\n\n## Summary\n\nFirst\n\n```ts\nconst value=1;\nmore();\n```\n";
  expect(buildCollapsedProposedPlanPreviewMarkdown(plan, { maxLines: 3 })).toBe(
    "First\n\n```ts\nconst value=1;\n```\n\n...",
  );
  expect(normalizePlanMarkdownForExport(plan + "  \n")).toBe(plan);
});

it("keeps structured steps, their risk, tools, and acceptance criteria in exported Markdown", () => {
  const contents = structuredPlanMarkdown({
    title: "Publish",
    summary: "Plan",
    steps: [
      { title: "Review", id: "1", risk: "consequential", tools: ["check"], detail: "Ask first" },
    ],
    assumptions: ["Ready"],
    successCriteria: ["Approved"],
  });
  for (const part of [
    "# Publish",
    "## 1. Review",
    "Risk: consequential",
    "Tools: check",
    "Ask first",
    "- Ready",
    "- Approved",
  ])
    expect(contents).toContain(part);
});
