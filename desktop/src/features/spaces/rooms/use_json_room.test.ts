import { act, renderHook, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import * as Y from "yjs";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";

const api = vi.hoisted(() => ({ saveVersion: vi.fn(), bytes: vi.fn(), content: vi.fn() }));
vi.mock("@/features/spaces/api/artifacts", () => ({ artifactsAPI: api }));
// Nobody can be reached, so the page opens from its file alone.
vi.mock("@/features/spaces/rooms/room_transport", () => ({
  roomTransport: () => Promise.reject(new Error("offline")),
}));

import { spaceArtifactEvent } from "@/features/spaces/artifacts/artifact_events";
import { pageCodec, savePage } from "@/features/spaces/page/page_codec";
import { useJsonRoom } from "./use_json_room";

const artifact = {
  id: "page",
  space_id: "space",
  name: "Plan.page",
  current_version: 1,
} as Artifact;
const written = (doc: Y.Doc) => doc.getText("body").toString();

function agentSaved(version: number) {
  window.dispatchEvent(
    new CustomEvent(spaceArtifactEvent, {
      detail: {
        id: 40 + version,
        space_id: "space",
        type: "artifact.changed",
        payload: { artifact: { ...artifact, current_version: version }, by_agent: true },
        created_at: "",
      },
    }),
  );
}

beforeEach(() => {
  for (const call of Object.values(api)) call.mockReset();
});

it("merges an agent's version into a page that isn't live, with what is typed there", async () => {
  const first = new Y.Doc();
  first.getText("body").insert(0, "Hello.");
  api.content.mockResolvedValue(new Blob([savePage(first)]));
  api.saveVersion.mockResolvedValue({ ...artifact, current_version: 3 });

  const view = renderHook(() => useJsonRoom(artifact, "page", pageCodec));
  await waitFor(() => expect(view.result.current.state).toBe("ready"));
  const opened = view.result.current;
  if (opened.state !== "ready") throw new Error("The page didn't open.");
  expect(opened.live).toBe(false);

  const agents = new Y.Doc();
  pageCodec.load(agents, savePage(opened.doc));
  agents.getText("body").insert(6, " Agent.");
  api.bytes.mockResolvedValue(new TextEncoder().encode(savePage(agents)));

  act(() => opened.doc.getText("body").insert(0, "Me: "));
  act(() => agentSaved(2));
  await waitFor(() => expect(written(opened.doc)).toBe("Me: Hello. Agent."));
  expect(api.bytes.mock.calls).toEqual([["space", "page", 2]]);

  // Leaving saves what is typed, with the agent's words in it.
  view.unmount();
  await waitFor(() => expect(api.saveVersion).toHaveBeenCalledTimes(1));
  const file = new Y.Doc();
  pageCodec.load(file, await (api.saveVersion.mock.calls[0]![2] as Blob).text());
  expect(written(file)).toBe("Me: Hello. Agent.");
});
