import type { jsonResult } from "@misty/runtime";

/** Loads the page code only when an agent works on a page. */
export async function runNotebookAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
): Promise<ReturnType<typeof jsonResult>> {
  return (await import("./page_tools")).runNotebookAction(spaceId, runId, action, input);
}
