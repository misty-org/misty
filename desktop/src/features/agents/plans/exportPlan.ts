import {
  buildProposedPlanMarkdownFilename,
  normalizePlanMarkdownForExport,
} from "@misty/agent-kit/plans/proposedPlan";

function downloadPlanAsTextFile(filename: string, contents: string): void {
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

export function exportPlan(markdown: string) {
  downloadPlanAsTextFile(
    buildProposedPlanMarkdownFilename(markdown),
    normalizePlanMarkdownForExport(markdown),
  );
}
