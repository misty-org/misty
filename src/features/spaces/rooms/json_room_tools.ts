import { decodeToolInput, joinAsAgent, type AgentInRoom } from "@misty/sdk";
import type * as Y from "yjs";
import { LocalToolRejected, type LocalToolHandler } from "@/features/agents";
import { invoke } from "@/native";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { agentOfRun } from "@/features/spaces/apps/app_agents";
import {
  registerStandbyTools,
  serveAppTools,
  unregisterStandbyTools,
} from "@/features/spaces/apps/app_tool_server";
import { personColor } from "@/shared/lib/person_tone";
import { openJsonRoom, type JsonRoom } from "./json_room";
import { roomKinds, type RoomKind } from "./room_kinds";

const READY_MS = 20_000;
const STAY_MS = 120_000;

export interface JsonRoomSession {
  key: string;
  name: string;
  artifact: Artifact;
  room: JsonRoom;
  agent: AgentInRoom;
  fields: Record<string, unknown>;
  timer: number;
  queue: Promise<unknown>;
}

export interface JsonToolKind {
  kind: RoomKind;
  appId: string;
  description: string;
  category: string;
  codec: { load(doc: Y.Doc, text: string): void; save(doc: Y.Doc): string };
  scope(doc: Y.Doc): Y.AbstractType<unknown>[];
}

const sessions = new Map<string, JsonRoomSession>();

export const documentProperty = {
  type: "string",
  description: "The file's name or its artifact id.",
};

export const toolText = (value: string) => ({ content: [{ type: "text" as const, text: value }] });

export function asText(input: Record<string, unknown>, key: string): string {
  const value = input[key];
  if (typeof value !== "string")
    throw new LocalToolRejected("invalid_request", `${key} has to be text.`);
  return value;
}

async function artifactNamed(spaceId: string, document: string, kind: RoomKind): Promise<Artifact> {
  const info = roomKinds[kind];
  const every = await artifactsAPI.list(spaceId).catch(() => {
    throw new LocalToolRejected("invalid_request", "The Space's files couldn't be listed.");
  });
  const wanted = document.trim().toLowerCase();
  const found =
    every.find((artifact) => artifact.id === document.trim()) ??
    every.find((artifact) => artifact.name.toLowerCase() === wanted) ??
    every.find((artifact) => artifact.name.toLowerCase() === `${wanted}.${info.extension}`);
  if (!found || !info.opens(found.name))
    throw new LocalToolRejected(
      "not_found",
      `There's no ${info.noun} called ${document} in this Space.`,
    );
  return found;
}

function end(session: JsonRoomSession) {
  window.clearTimeout(session.timer);
  if (sessions.get(session.key) === session) sessions.delete(session.key);
  session.agent.destroy();
  session.room.close();
}

function keep(session: JsonRoomSession) {
  window.clearTimeout(session.timer);
  session.timer = window.setTimeout(() => end(session), STAY_MS);
}

export async function openJsonSession(
  spaceId: string,
  document: string,
  runId: string,
  kind: JsonToolKind,
): Promise<JsonRoomSession> {
  const agent = await agentOfRun(runId);
  const artifact = await artifactNamed(spaceId, document, kind.kind);
  const key = `${kind.kind}:${spaceId}:${artifact.id}:${agent.id}`;
  const known = sessions.get(key);
  if (known && !known.room.room.lost()) {
    keep(known);
    return known;
  }
  if (known) end(known);
  let notice = "";
  let room: JsonRoom;
  try {
    room = await openJsonRoom(spaceId, artifact.id, kind.appId, kind.codec, {
      notice: (message) => (notice = message),
    });
  } catch (cause) {
    throw new LocalToolRejected(
      "app_tool_failed",
      cause instanceof Error ? cause.message : "The room couldn't be opened.",
    );
  }
  const ready = await Promise.race([
    room.ready.then(() => true),
    new Promise<boolean>((resolve) => window.setTimeout(() => resolve(false), READY_MS)),
  ]);
  if (!ready) {
    room.close();
    throw new LocalToolRejected(
      "app_tool_failed",
      notice || `${artifact.name} didn't open in time. Try again.`,
    );
  }
  if (!room.state().editable) {
    room.close();
    throw new LocalToolRejected("read_only", `You can see ${artifact.name} but not change it.`);
  }
  const joined = joinAsAgent(room.room, agent, { scope: kind.scope });
  const fields = { user: { name: agent.name, color: personColor(agent.id) } };
  joined.setFields(fields);
  const session: JsonRoomSession = {
    key,
    name: artifact.name,
    artifact,
    room,
    agent: joined,
    fields,
    timer: 0,
    queue: Promise.resolve(),
  };
  sessions.set(key, session);
  keep(session);
  return session;
}

export function setAgentField(session: JsonRoomSession, name: string, value: unknown) {
  session.fields = { ...session.fields, [name]: value };
  session.agent.setFields(session.fields);
}

export function inJsonSession<T>(session: JsonRoomSession, work: () => Promise<T> | T): Promise<T> {
  const run = session.queue.then(work, work);
  session.queue = run.catch(() => undefined);
  return run;
}

export function serveJsonRoomTools(
  spaceId: string,
  kind: JsonToolKind,
  definitions: {
    name: string;
    description: string;
    inputSchema: Record<string, unknown>;
    annotations: Record<string, unknown>;
  }[],
  handlers: Record<string, LocalToolHandler>,
): () => void {
  const named: Record<string, LocalToolHandler> = {};
  for (const { name, inputSchema } of definitions) {
    const handler = handlers[name];
    if (!handler) continue;
    named[`app.${kind.appId}.${name.replace(/[^A-Za-z0-9_-]/g, "_")}`] = (request) => {
      let input;
      try {
        input = decodeToolInput(request.input, inputSchema);
      } catch (error) {
        throw new LocalToolRejected(
          "invalid_request",
          error instanceof Error ? error.message : String(error),
        );
      }
      return handler({ ...request, input });
    };
  }
  const stopServing = serveAppTools();
  registerStandbyTools(named);
  void invoke("space_apps_describe", {
    apps: [
      {
        id: kind.appId,
        name: roomKinds[kind.kind].name,
        description: kind.description,
        category: kind.category,
      },
    ],
  }).catch(() => undefined);
  void invoke<number>("space_app_tools_standby", {
    appId: kind.appId,
    spaceId,
    tools: definitions,
  }).catch(() => undefined);
  return () => {
    stopServing();
    unregisterStandbyTools(Object.keys(named));
    void invoke("space_app_tools_withdraw", { appId: kind.appId }).catch(() => undefined);
    for (const open of [...sessions.values()])
      if (open.key.startsWith(`${kind.kind}:${spaceId}:`)) end(open);
  };
}
