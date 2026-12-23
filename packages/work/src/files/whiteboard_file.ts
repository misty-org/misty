/** A whiteboard as its file holds it. With nothing given it is an empty one. */
export const whiteboardText = (
  elements: readonly unknown[] = [],
  files: Record<string, unknown> = {},
) =>
  `${JSON.stringify({ type: "excalidraw", version: 2, source: "misty", elements, appState: {}, files }, null, 2)}\n`;
