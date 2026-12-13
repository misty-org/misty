import { apiResponse } from "@/api/client/request";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import type { SpaceRequestInit } from "./space_request_types";

type Request = <T>(path: string, init?: SpaceRequestInit) => Promise<T>;

type Wire = Partial<Artifact> & { id: string; name: string; last_version?: number };

interface UploadTarget {
  url: string;
  method?: string;
  headers?: Record<string, string>;
}

interface Upload {
  upload_id: string;
  present?: boolean;
  single?: UploadTarget;
  multipart?: { part_size: number; parts: { number: number; url: string }[] };
}

const MOST_PAGES = 50;
const MOST_TRIES = 3;

const spacePath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/artifacts`;
const artifactPath = (spaceId: string, id: string) =>
  `${spacePath(spaceId)}/${encodeURIComponent(id)}`;

function opened(wire: Wire): Artifact {
  return {
    space_id: "",
    mime: "application/octet-stream",
    size: 0,
    current_version: 0,
    version_count: 0,
    agent_id: "",
    thread_id: "",
    project_id: "",
    path: "",
    created_by: "",
    updated_by: "",
    created_at: "",
    updated_at: "",
    ...wire,
  };
}

const json = (method: string, body: unknown): SpaceRequestInit => ({
  method,
  body: JSON.stringify(body),
});

async function list(
  request: Request,
  spaceId: string,
  filter: Record<string, string | null>,
): Promise<Artifact[]> {
  const found: Artifact[] = [];
  let cursor = "";
  for (let page = 0; page < MOST_PAGES; page += 1) {
    const query = new URLSearchParams({ limit: "200" });
    for (const [name, value] of Object.entries(filter)) if (value) query.set(name, value);
    if (cursor) query.set("cursor", cursor);
    const answer = await request<{ artifacts?: Wire[]; next_cursor?: string }>(
      `${spacePath(spaceId)}?${query}`,
    );
    found.push(...(answer.artifacts ?? []).map(opened));
    cursor = answer.next_cursor ?? "";
    if (!cursor) break;
  }
  return found;
}

async function put(target: UploadTarget, body: Blob): Promise<string> {
  const headers = new Headers();
  for (const [name, value] of Object.entries(target.headers ?? {})) {
    if (!["content-length", "host", "connection"].includes(name.toLowerCase()))
      headers.set(name, value);
  }
  const response = await fetch(target.url, {
    method: target.method ?? "PUT",
    headers,
    body,
    credentials: "omit",
  });
  if (!response.ok) throw new Error("The upload didn't go through.");
  return response.headers.get("ETag") ?? "";
}

async function upload(request: Request, spaceId: string, bytes: Uint8Array): Promise<string> {
  const file = new Blob([bytes as Uint8Array<ArrayBuffer>]);
  const digest = await crypto.subtle.digest("SHA-256", bytes as Uint8Array<ArrayBuffer>);
  const sha256 = Array.from(new Uint8Array(digest), (byte) =>
    byte.toString(16).padStart(2, "0"),
  ).join("");
  const answer = await request<Upload>(
    `${spacePath(spaceId)}/uploads`,
    json("POST", { sha256, size: bytes.byteLength }),
  );
  if (answer.present) return answer.upload_id;
  const parts: { number: number; etag: string }[] = [];
  if (answer.single) await put(answer.single, file);
  else if (answer.multipart) {
    const size = answer.multipart.part_size;
    for (const part of answer.multipart.parts) {
      const start = (part.number - 1) * size;
      if (start >= file.size) continue;
      const etag = await put({ url: part.url }, file.slice(start, start + size));
      parts.push({ number: part.number, etag });
    }
  } else throw new Error("The server sent an upload Misty can't make.");
  await request(
    `${spacePath(spaceId)}/uploads/${encodeURIComponent(answer.upload_id)}/complete`,
    json("POST", parts.length ? { parts } : {}),
  );
  return answer.upload_id;
}

const named = (values: Record<string, string>) =>
  Object.fromEntries(Object.entries(values).filter(([, value]) => value));

async function create(
  request: Request,
  bytes: Uint8Array,
  header: (name: string) => string,
): Promise<Artifact> {
  const space = header("x-space");
  if (!header("x-project"))
    throw new Error("An artifact belongs to a Project. Pick one to save it in.");
  const uploadId = await upload(request, space, bytes);
  const wire = await request<Wire>(
    spacePath(space),
    json("POST", {
      id: `art_${crypto.randomUUID()}`,
      name: header("x-name").trim(),
      mime: header("x-mime"),
      path: header("x-path"),
      upload_id: uploadId,
      project_id: header("x-project"),
      ...named({ agent_id: header("x-agent"), thread_id: header("x-thread") }),
    }),
  );
  return opened(wire);
}

async function saveVersion(
  request: Request,
  bytes: Uint8Array,
  header: (name: string) => string,
): Promise<Artifact> {
  const space = header("x-space");
  const path = artifactPath(space, header("x-artifact"));
  for (let attempt = 1; ; attempt += 1) {
    const current = await request<Wire>(path);
    const uploadId = await upload(request, space, bytes);
    const version = Math.max(current.last_version ?? 0, current.current_version ?? 0) + 1;
    try {
      const wire = await request<Wire>(
        `${path}/versions`,
        json("POST", {
          upload_id: uploadId,
          version,
          ...named({ agent_id: header("x-agent"), thread_id: header("x-thread") }),
        }),
      );
      return opened(wire);
    } catch (cause) {
      const conflict = (cause as { code?: string }).code === "version_conflict";
      if (!conflict || attempt >= MOST_TRIES) throw cause;
    }
  }
}

export async function phoneArtifactCommand(
  request: Request,
  command: string,
  args: unknown,
  headers: Record<string, string> = {},
): Promise<unknown> {
  const values = args as Record<string, string> & { artifact: Wire; version: number | null };
  const header = (name: string) => decodeURIComponent(headers[name] ?? "");
  switch (command) {
    case "project_artifacts_list":
      return list(request, values.spaceId, {
        project_id: values.projectId,
        agent_id: values.agentId,
        thread_id: values.threadId,
      });
    case "project_artifact_get":
      return opened(await request<Wire>(artifactPath(values.spaceId, values.artifactId)));
    case "project_artifact_open":
      return opened(values.artifact);
    case "project_artifact_rename":
      return opened(
        await request<Wire>(
          artifactPath(values.spaceId, values.artifactId),
          json("PATCH", { name: values.name.trim() }),
        ),
      );
    case "project_artifact_content": {
      const version = values.version ? `?version=${values.version}` : "";
      const path = `${artifactPath(values.spaceId, values.artifactId)}/content${version}`;
      return (await apiResponse(path)).arrayBuffer();
    }
    case "project_artifact_create":
      return create(request, args as Uint8Array, header);
    case "project_artifact_save_version":
      return saveVersion(request, args as Uint8Array, header);
    default:
      throw new Error(`The phone has no ${command}.`);
  }
}
