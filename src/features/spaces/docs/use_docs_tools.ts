import { useEffect } from "react";
import { LocalToolRejected, type LocalToolHandler } from "@/features/agents";
import { invoke } from "@/native";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { agentOfRun } from "@/features/spaces/apps/app_agents";
import { registerStandbyTools, serveAppTools, unregisterStandbyTools } from "@/features/spaces/apps/app_tool_server";
import { personColor } from "@/shared/lib/person_tone";
import { DocsEditRejected, joinDocsAsAgent } from "./agent_typist";
import { openDocsRoom, type DocsRoom } from "./docs_room";

import { opensInDocs } from "./docs_route";

function appToolName(appId: string, tool: string): string {
  return `app.${appId}.${tool.replace(/[^A-Za-z0-9_-]/g, "_")}`;
}

/** The app id these tools are offered under: `app.docs.read`, `app.docs.edit`, `app.docs.append`. */
const DOCS = "docs";
const READY_MS = 20_000;

const documentProperty = {
  type: "string",
  description: "The document's name (such as Plan.md) or its artifact id.",
};

const definitions = [
  {
    name: "read",
    description:
      "Read a Markdown document in this Space as it is right now, including what people are typing in it.",
    inputSchema: {
      type: "object",
      properties: { document: documentProperty },
      required: ["document"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: true },
  },
  {
    name: "edit",
    description:
      "Replace a passage in a document. It is typed into the document under your own name and cursor, where the people reading it can watch, and it stays out of their undo. `find` must match the text exactly and sit inside one paragraph, heading or list item; read the document first. An empty `replace` deletes the passage.",
    inputSchema: {
      type: "object",
      properties: {
        document: documentProperty,
        find: { type: "string", description: "The exact words to replace." },
        replace: { type: "string", description: "What to type in their place." },
        all: { type: "boolean", description: "Replace every place it appears, not just one." },
      },
      required: ["document", "find", "replace"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
  {
    name: "append",
    description:
      "Add Markdown to the end of a document, typed in under your own name and cursor one block at a time.",
    inputSchema: {
      type: "object",
      properties: {
        document: documentProperty,
        markdown: { type: "string", description: "The Markdown to add." },
      },
      required: ["document", "markdown"],
      additionalProperties: false,
    },
    annotations: { readOnlyHint: false },
  },
];

const text = (value: string) => ({ content: [{ type: "text", text: value }] });

const asText = (input: Record<string, unknown>, key: string): string => {
  const value = input[key];
  if (typeof value !== "string")
    throw new LocalToolRejected("invalid_request", `${key} has to be text.`);
  return value;
};

async function artifactNamed(spaceId: string, document: string) {
  const every = await artifactsAPI.list(spaceId).catch(() => {
    throw new LocalToolRejected("invalid_request", "The Space's documents couldn't be listed.");
  });
  const wanted = document.trim().toLowerCase();
  const found =
    every.find((artifact) => artifact.id === document.trim()) ??
    every.find((artifact) => artifact.name.toLowerCase() === wanted);
  if (!found || !opensInDocs(found))
    throw new LocalToolRejected(
      "not_found",
      `There's no Markdown document called ${document} in this Space.`,
    );
  if (!found.project_id)
    throw new LocalToolRejected(
      "invalid_request",
      `${found.name} isn't in a Project, so it can't be edited live. Write the file instead.`,
    );
  return found;
}

/** Runs `work` in the document's room, which this call opens and leaves again. */
async function inRoom<T>(
  spaceId: string,
  document: string,
  work: (room: DocsRoom, name: string) => Promise<T>,
): Promise<T> {
  const artifact = await artifactNamed(spaceId, document);
  let notice = "";
  let room: DocsRoom;
  try {
    room = await openDocsRoom(spaceId, artifact.id, { notice: (message) => (notice = message) });
  } catch (cause) {
    throw new LocalToolRejected(
      "app_tool_failed",
      cause instanceof Error ? cause.message : "The document's room couldn't be opened.",
    );
  }
  try {
    const ready = await Promise.race([
      room.ready.then(() => true),
      new Promise<boolean>((resolve) => window.setTimeout(() => resolve(false), READY_MS)),
    ]);
    if (!ready)
      throw new LocalToolRejected(
        "app_tool_failed",
        notice || `${artifact.name} didn't open in time. Try again.`,
      );
    return await work(room, artifact.name);
  } finally {
    room.close();
  }
}

/**
 * Offers agents the Docs tools for a Space: they read a document and edit it through its live room,
 * so each edit is typed in under the agent's own name and cursor in everyone's open copy.
 */
export function useDocsTools(spaceId: string | undefined) {
  useEffect(() => {
    if (!spaceId) return;
    const stopServing = serveAppTools();
    const handlers: Record<string, LocalToolHandler> = {
      [appToolName(DOCS, "read")]: async ({ input }) =>
        inRoom(spaceId, asText(input, "document"), async (room) => text(room.markdown())),

      [appToolName(DOCS, "edit")]: async ({ input, runId }) => {
        const agent = await agentOfRun(runId);
        return inRoom(spaceId, asText(input, "document"), async (room, name) => {
          if (!room.state().editable)
            throw new LocalToolRejected("read_only", `You can see ${name} but not change it.`);
          const typist = joinDocsAsAgent(room, { ...agent, color: personColor(agent.id) });
          try {
            const changed = await typist.replace(
              asText(input, "find"),
              asText(input, "replace"),
              input.all === true,
            );
            return text(`Changed ${changed === 1 ? "1 place" : `${changed} places`} in ${name}.`);
          } catch (cause) {
            if (cause instanceof DocsEditRejected) throw new LocalToolRejected(cause.code, cause.message);
            throw cause;
          } finally {
            await typist.leave();
          }
        });
      },

      [appToolName(DOCS, "append")]: async ({ input, runId }) => {
        const agent = await agentOfRun(runId);
        return inRoom(spaceId, asText(input, "document"), async (room, name) => {
          if (!room.state().editable)
            throw new LocalToolRejected("read_only", `You can see ${name} but not change it.`);
          const typist = joinDocsAsAgent(room, { ...agent, color: personColor(agent.id) });
          try {
            await typist.append(asText(input, "markdown"));
            return text(`Added to the end of ${name}.`);
          } finally {
            await typist.leave();
          }
        });
      },
    };
    registerStandbyTools(handlers);
    void invoke("space_apps_describe", {
      apps: [
        {
          id: DOCS,
          name: "Docs",
          description: "Rich-text documents in this Space that people and agents edit together.",
          category: "text",
        },
      ],
    }).catch(() => undefined);
    void invoke<number>("space_app_tools_standby", { appId: DOCS, spaceId, tools: definitions }).catch(
      () => undefined,
    );
    return () => {
      stopServing();
      unregisterStandbyTools(Object.keys(handlers));
      void invoke("space_app_tools_withdraw", { appId: DOCS }).catch(() => undefined);
    };
  }, [spaceId]);
}
