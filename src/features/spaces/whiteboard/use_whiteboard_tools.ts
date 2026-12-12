import { useEffect } from "react";
import type { convertToExcalidrawElements as ConvertElements } from "@excalidraw/excalidraw";
import type {
  ExcalidrawElement,
  OrderedExcalidrawElement,
} from "@excalidraw/excalidraw/element/types";
import type { BinaryFileData } from "@excalidraw/excalidraw/types";
import { LocalToolRejected } from "@/features/agents";
import {
  asText,
  documentProperty,
  inJsonSession,
  openJsonSession,
  serveJsonRoomTools,
  setAgentField,
  toolText,
  type JsonToolKind,
} from "@/features/spaces/rooms/json_room_tools";
import { isFastForward, paceWait, useAgentPaceStore } from "@/features/spaces/rooms/agent_pace";
import { ELEMENTS_MAP, FILES_MAP, whiteboardCodec, whiteboardScope } from "./whiteboard_codec";

type ElementDrafts = NonNullable<Parameters<typeof ConvertElements>[0]>;

const kind: JsonToolKind = {
  kind: "whiteboard",
  appId: "whiteboard",
  description:
    "Collaborative Excalidraw whiteboards in this Space for diagrams, flowcharts, wireframes, and brainstorming.",
  category: "whiteboard",
  codec: whiteboardCodec,
  scope: whiteboardScope,
};

const EDITABLE_PROPS = new Set([
  "x",
  "y",
  "width",
  "height",
  "angle",
  "strokeColor",
  "backgroundColor",
  "fillStyle",
  "strokeWidth",
  "strokeStyle",
  "roughness",
  "opacity",
  "locked",
  "link",
  "text",
  "fontSize",
  "textAlign",
  "verticalAlign",
]);

function summarizeElement(element: ExcalidrawElement): Record<string, unknown> {
  const out: Record<string, unknown> = {
    id: element.id,
    type: element.type,
    x: Math.round(element.x),
    y: Math.round(element.y),
    width: Math.round(element.width),
    height: Math.round(element.height),
    strokeColor: element.strokeColor,
    backgroundColor: element.backgroundColor,
  };
  if ("text" in element) out.text = element.text;
  if ("containerId" in element && element.containerId) out.containerId = element.containerId;
  if (element.boundElements?.length) out.boundElements = element.boundElements.map((b) => b.id);
  if ("startBinding" in element && element.startBinding) out.from = element.startBinding.elementId;
  if ("endBinding" in element && element.endBinding) out.to = element.endBinding.elementId;
  return out;
}

const definitions = [
  {
    name: "whiteboard_read",
    description:
      "Read a whiteboard's live elements as JSON (id, type, position, size, colors, text, bindings).",
    inputSchema: {
      type: "object",
      properties: { board: documentProperty },
      required: ["board"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: true },
  },
  {
    name: "whiteboard_add",
    description:
      "Add elements to a whiteboard from skeletons (e.g. {type: 'rectangle', x, y, width, height, label: {text: 'API'}} or {type: 'arrow', start: {id}, end: {id}}).",
    inputSchema: {
      type: "object",
      properties: {
        board: documentProperty,
        elements: { type: "array", items: { type: "object" } },
      },
      required: ["board", "elements"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "whiteboard_add_mermaid",
    description:
      "Parse a Mermaid diagram (flowchart, sequence, class, etc.) into editable whiteboard elements and add them live.",
    inputSchema: {
      type: "object",
      properties: {
        board: documentProperty,
        mermaid: { type: "string", description: "Mermaid diagram definition." },
      },
      required: ["board", "mermaid"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "whiteboard_change",
    description:
      "Change properties (x, y, width, height, text, strokeColor, backgroundColor, etc.) of one or more elements by id.",
    inputSchema: {
      type: "object",
      properties: {
        board: documentProperty,
        changes: {
          type: "array",
          items: { type: "object", properties: { id: { type: "string" } }, required: ["id"] },
        },
      },
      required: ["board", "changes"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "whiteboard_remove",
    description: "Remove one or more elements from a whiteboard by id.",
    inputSchema: {
      type: "object",
      properties: {
        board: documentProperty,
        ids: { type: "array", items: { type: "string" } },
      },
      required: ["board", "ids"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false, destructiveHint: true },
  },
  {
    name: "whiteboard_clear",
    description: "Clear all elements from a whiteboard.",
    inputSchema: {
      type: "object",
      properties: { board: documentProperty },
      required: ["board"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false, destructiveHint: true },
  },
];

export function useWhiteboardTools(spaceId: string | undefined) {
  useEffect(() => {
    if (!spaceId) return;
    const open = (input: Record<string, unknown>, runId: string) =>
      openJsonSession(spaceId, asText(input, "board"), runId, kind);

    return serveJsonRoomTools(spaceId, kind, definitions, {
      whiteboard_read: async ({ input, runId }) => {
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          const list = [...map.values()].filter((el) => !el.isDeleted).map(summarizeElement);
          return toolText(JSON.stringify({ elements: list }, null, 2));
        });
      },
      whiteboard_add: async ({ input, runId }) => {
        if (!Array.isArray(input.elements) || !input.elements.length) {
          throw new LocalToolRejected("invalid_request", "Provide a non-empty elements array.");
        }
        const { convertToExcalidrawElements } = await import("@excalidraw/excalidraw");
        const skeletons = input.elements as ElementDrafts;
        const converted = convertToExcalidrawElements(skeletons, { regenerateIds: false });
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          session.agent.transact(() => {
            for (const el of converted) map.set(el.id, el as OrderedExcalidrawElement);
          });
          return toolText(`Added ${converted.length} element${converted.length === 1 ? "" : "s"}.`);
        });
      },
      whiteboard_add_mermaid: async ({ input, runId }) => {
        const mermaid = asText(input, "mermaid");
        const [{ convertToExcalidrawElements }, { parseMermaidToExcalidraw }] = await Promise.all([
          import("@excalidraw/excalidraw"),
          import("@excalidraw/mermaid-to-excalidraw"),
        ]);
        const parsed = await parseMermaidToExcalidraw(mermaid);
        const converted = convertToExcalidrawElements(parsed.elements, { regenerateIds: false });
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          const filesMap = session.agent.doc.getMap<BinaryFileData>(FILES_MAP);
          session.agent.transact(() => {
            for (const el of converted) map.set(el.id, el as OrderedExcalidrawElement);
            if (parsed.files) {
              for (const file of Object.values(parsed.files)) {
                filesMap.set(file.id, file);
              }
            }
          });
          return toolText(`Added Mermaid diagram (${converted.length} elements).`);
        });
      },
      whiteboard_change: async ({ input, runId }) => {
        if (!Array.isArray(input.changes) || !input.changes.length) {
          throw new LocalToolRejected("invalid_request", "Provide a non-empty changes array.");
        }
        const { newElementWith } = await import("@excalidraw/excalidraw");
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          let updatedCount = 0;
          session.agent.transact(() => {
            for (const raw of input.changes as Record<string, unknown>[]) {
              if (!raw || typeof raw.id !== "string") continue;
              const existing = map.get(raw.id);
              if (!existing) continue;
              const patch: Record<string, unknown> = {};
              for (const [k, v] of Object.entries(raw)) {
                if (EDITABLE_PROPS.has(k)) patch[k] = v;
              }
              const next = newElementWith(existing, patch as Partial<OrderedExcalidrawElement>);
              map.set(next.id, next);
              updatedCount += 1;
            }
          });
          return toolText(`Updated ${updatedCount} element${updatedCount === 1 ? "" : "s"}.`);
        });
      },
      whiteboard_remove: async ({ input, runId }) => {
        const ids = Array.isArray(input.ids)
          ? input.ids.filter((v: unknown): v is string => typeof v === "string")
          : [];
        const { newElementWith } = await import("@excalidraw/excalidraw");
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          let removed = 0;
          session.agent.transact(() => {
            for (const id of ids) {
              const existing = map.get(id);
              if (!existing || existing.isDeleted) continue;
              map.set(id, newElementWith(existing, { isDeleted: true }));
              removed += 1;
            }
          });
          return toolText(`Removed ${removed} element${removed === 1 ? "" : "s"}.`);
        });
      },
      whiteboard_clear: async ({ input, runId }) => {
        const { newElementWith } = await import("@excalidraw/excalidraw");
        const session = await open(input, runId);
        return inJsonSession(session, () => {
          const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
          session.agent.transact(() => {
            map.forEach((existing, id) => {
              if (!existing.isDeleted) map.set(id, newElementWith(existing, { isDeleted: true }));
            });
          });
          return toolText("Cleared the whiteboard.");
        });
      },
    });
  }, [spaceId]);
}

export async function runWhiteboardAction(
  spaceId: string,
  runId: string,
  action: string,
  input: Record<string, unknown>,
) {
  const session = await openJsonSession(spaceId, asText(input, "board"), runId, kind);
  return inJsonSession(session, async () => {
    const map = session.agent.doc.getMap<OrderedExcalidrawElement>(ELEMENTS_MAP);
    if (action === "read") {
      const list = [...map.values()].filter((el) => !el.isDeleted).map(summarizeElement);
      return toolText(JSON.stringify({ elements: list }, null, 2));
    }

    const pace = useAgentPaceStore.getState();
    const agentId = runId || "agent";
    const agentName = session.agent.agent.name;
    const placePaced = async (
      converted: OrderedExcalidrawElement[],
      detail: string,
      files?: Record<string, BinaryFileData>,
    ) => {
      const filesMap = session.agent.doc.getMap<BinaryFileData>(FILES_MAP);
      if (files) {
        session.agent.transact(() => {
          for (const file of Object.values(files)) filesMap.set(file.id, file);
        });
      }
      if (converted.length <= 1 || isFastForward()) {
        session.agent.transact(() => {
          for (const el of converted) map.set(el.id, el);
        });
        return;
      }
      const maxSteps = 32;
      const batchSize = Math.max(1, Math.ceil(converted.length / maxSteps));
      for (let i = 0; i < converted.length; i += batchSize) {
        if (isFastForward()) {
          session.agent.transact(() => {
            for (const el of converted.slice(i)) map.set(el.id, el);
          });
          break;
        }
        const batch = converted.slice(i, i + batchSize);
        const focus = batch[batch.length - 1]!;
        const px = (focus.x ?? 0) + (focus.width ?? 0) / 2;
        const py = (focus.y ?? 0) + (focus.height ?? 0) / 2;
        setAgentField(session, "pointer", { x: px, y: py, tool: "pointer" });
        setAgentField(session, "selectedElementIds", { [focus.id]: true });
        pace.updateWork(session.artifact.id, agentId, {
          detail: `${detail} (${Math.min(i + batchSize, converted.length)}/${converted.length})`,
        });
        session.agent.transact(() => {
          for (const el of batch) map.set(el.id, el);
        });
        if (i + batchSize < converted.length) await paceWait(65);
      }
      setAgentField(session, "selectedElementIds", {});
    };

    pace.beginWork(session.artifact.id, {
      agentId,
      name: String(agentName),
      detail: action === "add_mermaid" ? "Drawing diagram" : `Editing whiteboard (${action})`,
      target: { kind: "whiteboard" },
    });
    try {
      if (action === "add") {
        if (!Array.isArray(input.elements) || !input.elements.length) {
          throw new LocalToolRejected("invalid_request", "Provide a non-empty elements array.");
        }
        const { convertToExcalidrawElements } = await import("@excalidraw/excalidraw");
        const converted = convertToExcalidrawElements(input.elements as ElementDrafts, {
          regenerateIds: false,
        }) as OrderedExcalidrawElement[];
        await placePaced(converted, "Drawing shapes");
        return toolText(`Added ${converted.length} element${converted.length === 1 ? "" : "s"}.`);
      }
      if (action === "add_mermaid") {
        const mermaid = asText(input, "mermaid");
        const [{ convertToExcalidrawElements }, { parseMermaidToExcalidraw }] = await Promise.all([
          import("@excalidraw/excalidraw"),
          import("@excalidraw/mermaid-to-excalidraw"),
        ]);
        const parsed = await parseMermaidToExcalidraw(mermaid);
        const converted = convertToExcalidrawElements(parsed.elements, {
          regenerateIds: false,
        }) as OrderedExcalidrawElement[];
        await placePaced(converted, "Drawing Mermaid diagram", parsed.files);
        return toolText(`Added Mermaid diagram (${converted.length} elements).`);
      }
      if (action === "update") {
        const id = asText(input, "id");
        const existing = map.get(id);
        if (!existing) throw new LocalToolRejected("not_found", `Element ${id} not found.`);
        const { newElementWith } = await import("@excalidraw/excalidraw");
        const rawPatch =
          typeof input.patch === "object" && input.patch !== null
            ? (input.patch as Record<string, unknown>)
            : {};
        const patch: Record<string, unknown> = {};
        for (const [k, v] of Object.entries(rawPatch)) {
          if (EDITABLE_PROPS.has(k)) patch[k] = v;
        }
        setAgentField(session, "pointer", {
          x: (existing.x ?? 0) + (existing.width ?? 0) / 2,
          y: (existing.y ?? 0) + (existing.height ?? 0) / 2,
          tool: "pointer",
        });
        session.agent.transact(() => {
          map.set(id, newElementWith(existing, patch as Partial<OrderedExcalidrawElement>));
        });
        return toolText(`Updated element ${id}.`);
      }
      if (action === "remove") {
        const ids = Array.isArray(input.ids)
          ? input.ids.filter((v): v is string => typeof v === "string")
          : [];
        const { newElementWith } = await import("@excalidraw/excalidraw");
        let removed = 0;
        session.agent.transact(() => {
          for (const id of ids) {
            const existing = map.get(id);
            if (!existing || existing.isDeleted) continue;
            map.set(id, newElementWith(existing, { isDeleted: true }));
            removed += 1;
          }
        });
        return toolText(`Removed ${removed} element${removed === 1 ? "" : "s"}.`);
      }
      if (action === "clear") {
        const { newElementWith } = await import("@excalidraw/excalidraw");
        let removed = 0;
        session.agent.transact(() => {
          for (const [id, existing] of map.entries()) {
            if (existing.isDeleted) continue;
            map.set(id, newElementWith(existing, { isDeleted: true }));
            removed += 1;
          }
        });
        return toolText(`Cleared ${removed} element${removed === 1 ? "" : "s"}.`);
      }
      if (action === "undo") return toolText(session.agent.undo() ? "Undone." : "Nothing to undo.");
      if (action === "redo") return toolText(session.agent.redo() ? "Redone." : "Nothing to redo.");
      throw new LocalToolRejected("invalid_request", `Unknown whiteboard action: ${action}`);
    } finally {
      pace.endWork(session.artifact.id, agentId);
    }
  });
}
