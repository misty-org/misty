/** A whiteboard as its file holds it. With nothing given it is an empty one. */
export const whiteboardText = (
  elements: readonly unknown[] = [],
  files: Record<string, unknown> = {},
  flows?: readonly unknown[],
) =>
  `${JSON.stringify(
    {
      type: "excalidraw",
      version: 2,
      source: "misty",
      elements,
      appState: {},
      files,
      ...(flows && flows.length ? { flows } : {}),
    },
    null,
    2,
  )}\n`;
