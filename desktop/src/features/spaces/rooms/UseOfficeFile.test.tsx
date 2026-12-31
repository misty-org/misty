import { act, cleanup, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";

const api = vi.hoisted(() => ({ saveVersion: vi.fn(), bytes: vi.fn() }));
const notify = vi.hoisted(() => vi.fn());
const live = vi.hoisted(() => ({
  broadcast: vi.fn(),
  remote: undefined as undefined | ((bytes: Uint8Array, version?: number) => void),
}));
vi.mock("@/features/spaces/api/artifacts", () => ({ artifactsAPI: api }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<Record<string, unknown>>()),
  notify,
}));
vi.mock("./officeLiveRoom", () => ({
  useOfficeLiveRoom: (_space: string, _id: string, _kind: string, remote: typeof live.remote) => {
    live.remote = remote;
    return { peers: [], broadcastBytes: live.broadcast };
  },
}));
const Editor = vi.hoisted(() => (props: { host: { document: { bytes: Uint8Array } } }) => (
  <p>Shows {[...props.host.document.bytes].join(" ")}</p>
));
vi.mock("@misty-ui/desktop/docs", () => ({ DocsEditor: Editor }));
vi.mock("@misty-ui/desktop/sheets", () => ({ SheetsEditor: Editor }));
vi.mock("@misty-ui/desktop/slides", () => ({ SlidesEditor: Editor }));

import { spaceArtifactEvent } from "@/features/spaces/artifacts/artifactEvents";
import { DocsEditorView } from "@/features/spaces/docs/DocsEditorView";
import { SheetsEditorView } from "@/features/spaces/sheets/SheetsEditorView";
import { SlidesEditorView } from "@/features/spaces/slides/SlidesEditorView";
import { useOfficeFile } from "./useOfficeFile";

const FIRST = new Uint8Array([1]);
const MINE = new Uint8Array([9]);
const AGENTS = new Uint8Array([2]);
const fileAt = (id: string, current_version: number) =>
  ({ id, space_id: "space", name: "Plan.docx", current_version }) as Artifact;

let events = 0;
async function saved(id: string, version: number, byAgent = true) {
  await act(async () => {
    window.dispatchEvent(
      new CustomEvent(spaceArtifactEvent, {
        detail: {
          id: (events += 1),
          space_id: "space",
          type: "artifact.changed",
          payload: { artifact: fileAt(id, version), ...(byAgent && { by_agent: true }) },
          created_at: "",
        },
      }),
    );
    await vi.advanceTimersByTimeAsync(0);
  });
}
const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

let files = 0;
/** A document that is open, with an editor that holds bytes and says when a person types in them. */
async function openFile() {
  const id = `file-${(files += 1)}`;
  api.bytes.mockResolvedValueOnce(FIRST);
  const view = renderHook(() => useOfficeFile(fileAt(id, 1), "docs", "It couldn't open."));
  await wait(0);
  api.bytes.mockClear();
  const host = view.result.current.host!;
  const editor = {
    bytes: host.document.bytes,
    type(bytes: Uint8Array) {
      editor.bytes = bytes;
      view.result.current.frame.onInputCapture();
      host.changed();
    },
  };
  host.bindSave(
    () => void host.save({ bytes: editor.bytes, name: "", mimeType: "x/y", format: "docx" }),
  );
  host.bindRemoteBytes((bytes) => {
    editor.bytes = bytes;
  });
  return { id, view, editor };
}
const sent = async (call: number) =>
  new Uint8Array(await (api.saveVersion.mock.calls[call]![2] as Blob).arrayBuffer());

beforeEach(() => {
  vi.useFakeTimers();
  for (const call of [...Object.values(api), notify, live.broadcast]) call.mockReset();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

it("shows what an agent saved in a file nobody is typing in", async () => {
  const { id, editor } = await openFile();
  api.bytes.mockResolvedValue(AGENTS);
  await saved(id, 2);
  await saved(id, 2);
  await wait(5000);
  expect(api.bytes.mock.calls).toEqual([["space", id, 2]]);
  expect(editor.bytes).toBe(AGENTS);
  expect(api.saveVersion).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
});

it("keeps typing that isn't saved yet, as the next version, and says that both are there", async () => {
  const { id, editor } = await openFile();
  api.bytes.mockResolvedValue(AGENTS);
  api.saveVersion.mockResolvedValue(fileAt(id, 3));
  editor.type(MINE);
  await saved(id, 2);
  await wait(1000);
  expect(editor.bytes).toBe(MINE);

  await wait(4000);
  expect(await sent(0)).toEqual(MINE);
  expect(api.saveVersion).toHaveBeenCalledTimes(1);
  expect(editor.bytes).toBe(MINE);
  expect(notify.mock.calls).toEqual([
    [
      {
        message:
          "An agent changed Plan.docx too. Your changes are saved as the newest version, and the agent's version is in the file's history.",
      },
    ],
  ]);
});

it("saves again when an agent's save got in the way of the person's", async () => {
  const { id, editor } = await openFile();
  api.bytes.mockResolvedValue(AGENTS);
  api.saveVersion.mockRejectedValueOnce(new Error("Version conflict"));
  api.saveVersion.mockResolvedValue(fileAt(id, 3));
  editor.type(MINE);
  await saved(id, 2);
  await wait(6000);
  expect(api.saveVersion).toHaveBeenCalledTimes(2);
  expect(await sent(1)).toEqual(MINE);
  expect(editor.bytes).toBe(MINE);
  expect(notify).toHaveBeenCalledTimes(1);
  expect(notify.mock.calls[0]![0].message).toContain("An agent changed Plan.docx too.");
});

it("waits while the person is in the middle of a cell, and then shows the agent's version", async () => {
  const { id, view, editor } = await openFile();
  const cell = document.createElement("textarea");
  const frame = document.body.appendChild(document.createElement("div"));
  frame.append(cell);
  view.result.current.frame.ref.current = frame;
  cell.value = "=SUM(";
  cell.focus();
  api.bytes.mockResolvedValue(AGENTS);
  await saved(id, 2);
  await wait(3000);
  expect(editor.bytes).toBe(FIRST);

  // They leave the cell as it was.
  cell.value = "";
  await wait(1000);
  expect(editor.bytes).toBe(AGENTS);
  frame.remove();
});

it("leaves a person's version to the live room, and what a rename says alone", async () => {
  const { id, editor } = await openFile();
  await saved(id, 1);
  await saved(id, 2, false);
  await saved(id, 2);
  expect(api.bytes).not.toHaveBeenCalled();

  live.remote!(AGENTS, 2);
  expect(editor.bytes).toBe(AGENTS);
  // Something sent before that arrives after it.
  live.remote!(FIRST, 1);
  expect(editor.bytes).toBe(AGENTS);
});

it.each([
  ["Docs", DocsEditorView],
  ["Sheets", SheetsEditorView],
  ["Slides", SlidesEditorView],
])("%s shows an agent's version", async (name, View) => {
  vi.useRealTimers();
  api.bytes.mockResolvedValueOnce(FIRST).mockResolvedValue(AGENTS);
  render(<View artifact={fileAt(name, 1)} />);
  await screen.findByText("Shows 1");
  act(() => {
    window.dispatchEvent(
      new CustomEvent(spaceArtifactEvent, {
        detail: {
          id: (events += 1),
          space_id: "space",
          type: "artifact.changed",
          payload: { artifact: fileAt(name, 2), by_agent: true },
          created_at: "",
        },
      }),
    );
  });
  await screen.findByText("Shows 2");
});
