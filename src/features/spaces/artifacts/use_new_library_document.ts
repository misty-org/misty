import { useState } from "react";
import { notify } from "@misty/ui";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { tasksAPI } from "@/features/spaces/tasks/tasks_api";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import {
  getBlankDocxBytes,
  getBlankPptxBytes,
  getBlankXlsxBytes,
} from "@/features/spaces/library/library_warmup";
import { roomKinds, roomPath, type RoomKind } from "@/features/spaces/rooms/room_kinds";
import { announceArtifact } from "./artifact_events";
import { registerPendingArtifact } from "./artifact_handoff";
import type { Artifact } from "./artifact_types";

const blankOffice: Partial<Record<RoomKind, () => Promise<Uint8Array>>> = {
  docs: getBlankDocxBytes,
  sheets: getBlankXlsxBytes,
  slides: getBlankPptxBytes,
};

export const failureText = (cause: unknown, fallback: string) =>
  cause instanceof Error && cause.message
    ? cause.message
    : typeof cause === "string" && cause
      ? cause
      : fallback;

function freeName(kind: RoomKind, artifacts: Artifact[]) {
  const info = roomKinds[kind];
  const taken = new Set(artifacts.map((artifact) => artifact.name.toLocaleLowerCase()));
  let name = `Untitled ${info.noun}.${info.extension}`;
  for (let n = 2; taken.has(name.toLocaleLowerCase()); n += 1)
    name = `Untitled ${info.noun} ${n}.${info.extension}`;
  return name;
}

async function starterContent(kind: RoomKind): Promise<Blob> {
  const info = roomKinds[kind];
  const blank = blankOffice[kind];
  if (!blank) return new Blob([info.starter], { type: info.mime });
  const raw = await blank();
  const copy = new Uint8Array(raw.byteLength);
  copy.set(raw);
  return new Blob([copy], { type: info.mime });
}

export function useNewLibraryDocument(options: {
  spaceId: string;
  projectId?: string;
  room?: RoomKind;
  artifacts: Artifact[];
}) {
  const { spaceId, projectId, room, artifacts } = options;
  const [making, setMaking] = useState(false);

  const newDocument = (kind: RoomKind = room ?? "docs") => {
    const info = roomKinds[kind];
    const name = freeName(kind, artifacts);
    const pendingId = `pending_${crypto.randomUUID()}`;
    const nowIso = new Date().toISOString();
    const placeholder: Artifact = {
      id: pendingId,
      space_id: spaceId,
      name,
      mime: info.mime,
      size: 0,
      current_version: 1,
      version_count: 1,
      agent_id: "",
      thread_id: "",
      project_id: projectId ?? "",
      path: "",
      created_by: "",
      updated_by: "",
      created_at: nowIso,
      updated_at: nowIso,
    };

    const creation = (async () => {
      setMaking(true);
      try {
        const home =
          projectId ??
          (await tasksAPI.projects(spaceId).catch(() => ({ projects: [] }))).projects[0]?.id;
        const made = await artifactsAPI.create(spaceId, name, await starterContent(kind), {
          mime: info.mime,
          ...(home ? { project_id: home } : {}),
        });
        announceArtifact(made);
        return made;
      } finally {
        setMaking(false);
      }
    })();

    const initialBytes = blankOffice[kind] ? new Uint8Array(0) : undefined;
    registerPendingArtifact(pendingId, placeholder, creation, initialBytes);
    requestOpenRoute(roomPath(spaceId, kind, pendingId), true);
    void creation.catch((cause: unknown) => {
      notify({ message: failureText(cause, `The ${info.noun} couldn't be made.`), tone: "error" });
    });
  };

  return { making, newDocument };
}
