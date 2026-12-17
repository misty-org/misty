import { expect, it, vi } from "vitest";
import { answerAppCall } from "@/features/spaces/apps/app_tool_server";
import { serveJsonRoomTools } from "./json_room_tools";
import { whiteboardCodec, whiteboardScope } from "@/features/spaces/whiteboard/whiteboard_codec";

vi.mock("@/native", () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock("@/features/agents", () => ({
  LocalToolRejected: class extends Error {
    constructor(
      readonly code: string,
      message: string,
    ) {
      super(message);
    }
  },
}));
vi.mock("@/features/spaces/apps/app_agents", () => ({}));
vi.mock("@/features/spaces/api/artifacts", () => ({}));
vi.mock("./json_room", () => ({}));

it("decodes the standalone whiteboard input before calling the handler and rejects malformed JSON", async () => {
  const add = vi.fn(async () => "added");
  const stop = serveJsonRoomTools(
    "space",
    {
      kind: "whiteboard",
      appId: "whiteboard",
      category: "whiteboard",
      description: "Whiteboard",
      codec: whiteboardCodec,
      scope: whiteboardScope,
    },
    [
      {
        name: "whiteboard_add",
        description: "Add",
        inputSchema: {
          type: "object",
          properties: { elements: { type: "array", items: { type: "object" } } },
        },
        annotations: {},
      },
    ],
    { whiteboard_add: add },
  );
  try {
    const call = (elements: string) =>
      answerAppCall(
        {
          id: "test",
          call_id: "test",
          run_id: "test",
          name: "app.whiteboard.whiteboard_add",
          input: { board: "sample", elements },
        },
        new AbortController().signal,
      );
    const shapes = [
      { type: "rectangle", x: 10, y: 40 },
      { type: "text", text: "[]" },
    ];
    expect(await call(JSON.stringify(shapes))).toMatchObject({ state: "done" });
    expect(add).toHaveBeenCalledWith(
      expect.objectContaining({ input: { board: "sample", elements: shapes } }),
    );
    expect(await call("{bad")).toMatchObject({ state: "failed", code: "invalid_request" });
    expect(add).toHaveBeenCalledTimes(1);
  } finally {
    stop();
  }
});
