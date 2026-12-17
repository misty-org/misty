import { useEffect, useState } from "react";
import { onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { spaceRequest } from "@/features/spaces/api/api";
import { mimeOfName, newArtifactId } from "@/features/spaces/api/artifacts";
import {
  downloadProtectedFile,
  fetchProtectedBlob,
} from "@/features/spaces/api/protected_download";
import type { Artifact } from "./artifact_types";

import { announceArtifact } from "./artifact_events";
export type CopySource = { kind: "personal"; id: string; version: number };
export type Destination = { id: string; name: string; audience: string };
export type CopyRequest = { source: CopySource; destination: string; nonce: string };
export type CopyReview = {
  name: string;
  mime: string;
  size: number;
  version: number;
  confirmation: string;
  destination: Destination;
};
export type NamedGrant = {
  id: string;
  name: string;
  mime: string;
  size: number;
  recipient_id?: string;
  owner_id?: string;
  expires_at?: string | null;
  recipient_name: string;
  owner_name: string;
  version: number;
  pinned: boolean;
};
export type LibraryPage = { artifacts: Artifact[]; next_cursor?: string };

function checkedLifetime(seconds: number) {
  if (![0, 3600, 86400, 604800, 2592000].includes(seconds)) throw Error("Invalid link lifetime.");
  return seconds;
}

const post = (body: unknown) => ({ method: "POST", body: JSON.stringify(body) });
const personal = (id: string) => "/library/personal/" + encodeURIComponent(id);
export const libraryAPI = {
  destinations: (signal?: AbortSignal) =>
    spaceRequest<Destination[]>("/library/destinations", { signal }),
  review: (input: CopyRequest, signal?: AbortSignal) =>
    spaceRequest<CopyReview>("/library/copies/review", { ...post(input), signal }),
  async copy(input: CopyRequest, review: CopyReview) {
    if (
      !review.confirmation ||
      review.destination.id !== input.destination ||
      review.version !== input.source.version
    )
      throw new Error("Review the destination again.");
    const result = await spaceRequest<Artifact>(
      "/library/copies",
      post({ ...input, confirmation: review.confirmation }),
    );
    if (result.space_id) announceArtifact(result);
    return result;
  },
  list: (q: string, cursor: string, signal?: AbortSignal) =>
    spaceRequest<LibraryPage>("/library/personal?" + new URLSearchParams({ q, cursor }), {
      signal,
      cache: "no-store",
    }),
  async save(file: File, previous?: Artifact) {
    const id = previous?.id ?? newArtifactId();
    return spaceRequest<Artifact>(
      personal(id) + "?version=" + ((previous?.current_version ?? 0) + 1),
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/octet-stream",
          "X-Misty-Filename": encodeURIComponent(previous?.name ?? file.name),
          "X-Misty-Mime": previous?.mime || file.type || mimeOfName(file.name),
        },
        body: file,
      },
    );
  },
  shared: (signal?: AbortSignal) =>
    spaceRequest<NamedGrant[]>("/library/shared", { signal, cache: "no-store" }),
  grants: (id: string, signal?: AbortSignal) =>
    spaceRequest<NamedGrant[]>(personal(id) + "/grants", { signal, cache: "no-store" }),
  grant(id: string, username: string, version: number, seconds = 0) {
    const ttl = checkedLifetime(seconds);
    // A legacy /grants endpoint could ignore an unknown expiry field. Never fall back.
    return spaceRequest<NamedGrant>(
      personal(id) + (ttl ? "/grants/expiring" : "/grants"),
      post({
        username: username.trim().replace(/^@/, ""),
        pinned_version: version,
        ...(ttl ? { ttl_seconds: ttl } : {}),
      }),
    );
  },
  grantExpiry: (id: string, seconds: number) =>
    spaceRequest<NamedGrant>("/library/grants/" + encodeURIComponent(id), {
      method: "PATCH",
      body: JSON.stringify({ ttl_seconds: checkedLifetime(seconds) }),
    }),
  revoke: (id: string) =>
    spaceRequest("/library/grants/" + encodeURIComponent(id), { method: "DELETE" }),

  content: (item: Artifact | NamedGrant, version: number, signal: AbortSignal) =>
    fetchProtectedBlob(contentPath(item, version), { cache: "no-store", signal }),
  download: (item: Artifact | NamedGrant, version: number, signal?: AbortSignal) =>
    downloadProtectedFile(contentPath(item, version), item.name, { cache: "no-store", signal }),
};

function contentPath(item: Artifact | NamedGrant, version: number) {
  return "pinned" in item
    ? "/library/shared/" + encodeURIComponent(item.id) + "/content"
    : personal(item.id) + "/content?version=" + version;
}

export function usePersonalFiles() {
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState("");
  const [next, setNext] = useState("");
  const [files, setFiles] = useState<Artifact[]>();
  const [error, setError] = useState(false);
  const [revision, setRevision] = useState(0);
  useEffect(
    () =>
      onRealtimeMessage("control", (event) => {
        if (event.action === "library.changed") {
          setCursor("");
          setRevision((n) => n + 1);
        }
      }),
    [],
  );
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    setNext("");
    setError(false);
    const timer = window.setTimeout(
      () => {
        void libraryAPI
          .list(query, cursor, signal)
          .then((page) => {
            if (signal.aborted) return;
            if (!Array.isArray(page.artifacts)) throw new Error("Invalid file list");
            setFiles((previous) =>
              cursor
                ? Array.from(
                    new Map(
                      [...(previous ?? []), ...page.artifacts].map((item) => [item.id, item]),
                    ).values(),
                  )
                : page.artifacts,
            );
            setNext(page.next_cursor ?? "");
          })
          .catch(() => {
            if (!signal.aborted) setError(true);
          });
      },
      query && !cursor ? 180 : 0,
    );
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [query, cursor, revision]);
  return {
    files,
    error,
    query,
    search(value: string) {
      if (value === query) return;
      setFiles(undefined);
      setCursor("");
      setQuery(value);
    },
    more: next ? () => setCursor(next) : undefined,
    reload() {
      setCursor("");
      setRevision((n) => n + 1);
    },
  };
}
