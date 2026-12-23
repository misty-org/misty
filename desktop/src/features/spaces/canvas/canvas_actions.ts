/** Loads the canvas editor code only when an agent works in a canvas. */
export async function runCanvasAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
) {
  return (await import("./canvas_tools")).runCanvasAction(spaceId, runId, action, input);
}
