import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, afterEach, expect, it, vi } from "vitest";
import JSZip from "jszip";
import { TooltipProvider } from "@misty/ui";
import { LibraryZipButton } from "./LibraryZipButton";
import { downloadLibraryZip, exportScope } from "./library_zip";
import type { Artifact } from "./artifact_types";
import { PersonalFileDetails } from "./PersonalFileDetails";

const host = vi.hoisted(() => ({
  space: "alpha" as string | null,
  account: "user",
  epoch: 1,
  rows: [] as Artifact[],
  bytes: vi.fn(),
  get: vi.fn(),
  personal: vi.fn(),
}));
vi.mock("@/features/spaces/api/artifacts", () => ({
  artifactsAPI: { get: host.get, bytes: host.bytes },
}));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: host.space }),
  currentProfile: () => ({ id: "desktop" }),
  currentWindowId: () => "first",
}));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.epoch,
  readAPIAccountId: () => host.account,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("./use_space_artifacts", () => ({
  spaceArtifactsNow: () => ({ loaded: true, artifacts: host.rows, error: "" }),
}));
vi.mock("./personal_library", () => ({ libraryAPI: { content: host.personal } }));
vi.mock("./PersonalFileSharing", () => ({ CopyToSpace: () => null, FileSharing: () => null }));

function file(id: string, name: string, space = "alpha"): Artifact {
  return {
    id,
    name,
    space_id: space,
    mime: "text/plain",
    current_version: 3,
    version_count: 3,
    size: 2,
    agent_id: "",
    thread_id: "",
    path: "",
    created_by: "",
    updated_by: "",
    created_at: "",
    updated_at: "",
  };
}
const bytes = new Uint8Array([75, 85]);
const row = (f: Artifact) => ({
  id: f.id,
  name: f.name,
  version: f.current_version,
  size: f.size,
  type: "Text",
});
const download = (
  selected = host.rows,
  signal = new AbortController().signal,
  progress = vi.fn(),
) =>
  downloadLibraryZip({
    space: host.space ?? undefined,
    owner: exportScope(),
    rows: selected.map(row),
    signal,
    progress,
    current: () => new Map(selected.map((f) => [f.id, f])),
  });
const urls = vi.fn((_blob: Blob) => "blob:local-test");
const click = vi.fn();
beforeEach(() => {
  host.account = "user";
  host.space = "alpha";
  host.epoch = 1;
  host.rows = [file("first", "report.md"), file("second", "REPORT.md")];
  host.get
    .mockReset()
    .mockImplementation(async (_s, id) => host.rows.find((each) => each.id === id));
  host.bytes.mockReset().mockResolvedValue(bytes);
  host.personal.mockReset().mockResolvedValue(new Blob([bytes]));
  click.mockReset();
  urls.mockClear();
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(click);
  URL.createObjectURL = urls;
  URL.revokeObjectURL = vi.fn();
  if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it("downloads only explicitly selected artifact versions and handles names as flat ZIP entries", async () => {
  host.rows.push(file("three", "../unsafe/secret"), file("four", "NUL.txt"));
  render(
    <TooltipProvider>
      <LibraryZipButton space="alpha" files={host.rows} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: "Download files as ZIP" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Select visible files" }));
  expect(host.bytes).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Download ZIP" }));
  await waitFor(() => expect(click).toHaveBeenCalledOnce());
  expect(host.bytes.mock.calls).toEqual(host.rows.map((f) => ["alpha", f.id, 3]));
  expect(host.personal).not.toHaveBeenCalled();
  const zip = await JSZip.loadAsync(await urls.mock.calls[0]![0].arrayBuffer());
  expect(Object.keys(zip.files)).toEqual([
    "report.md",
    "REPORT (2).md",
    "_unsafe_secret",
    "_NUL.txt",
  ]);
  expect(await zip.file("report.md")!.async("uint8array")).toEqual(bytes);
});

it("uses only exact private versions and never exports grant entries", async () => {
  host.space = null;
  host.rows = [file("a", "memo.txt", "")];
  await download();
  expect(host.personal).toHaveBeenCalledWith(host.rows[0], 3, expect.any(AbortSignal));
  expect(host.get).not.toHaveBeenCalled();
  expect(click).toHaveBeenCalledOnce();
  const granted = { ...host.rows[0]!, pinned: true };
  await expect(download([granted])).rejects.toThrow();
  expect(host.personal).toHaveBeenCalledOnce();
  expect(click).toHaveBeenCalledOnce();
});

it.each(["version", "account", "generation", "space", "removed", "cancel", "size", "permission"])(
  "stops on %s changes without a partial export",
  async (reason) => {
    const controller = new AbortController();
    host.bytes.mockImplementationOnce(async () => {
      switch (reason) {
        case "space":
          host.space = "beta";
          break;
        case "version":
          host.rows[1]!.current_version++;
          break;
        case "account":
          host.account = "other";
          break;
        case "generation":
          host.epoch++;
          break;
        case "removed":
          host.rows = [];
          break;
        case "cancel":
          controller.abort();
          break;
        case "size":
          return new Uint8Array(3);
        case "permission":
          throw Error("denied");
      }
      return bytes;
    });
    await expect(download(host.rows, controller.signal)).rejects.toThrow();
    expect(host.get).toHaveBeenCalledOnce();
    expect(host.bytes).toHaveBeenCalledOnce();
    expect(click).not.toHaveBeenCalled();
    expect(urls).not.toHaveBeenCalled();
  },
);

it("does not read mismatched server versions, unbounded sizes or unrelated rows", async () => {
  host.get.mockResolvedValueOnce({ ...host.rows[0], current_version: 8 });
  await expect(download()).rejects.toThrow();
  await expect(download([file("a", "other", "beta")])).rejects.toThrow();
  await expect(download([{ ...host.rows[1]!, size: 64 * 1024 * 1024 }])).rejects.toThrow();
  expect(host.bytes).not.toHaveBeenCalled();
  expect(click).not.toHaveBeenCalled();
});

it("drops even an already rendered HTML preview immediately when the named grant expires", async () => {
  host.personal.mockResolvedValue(new Blob(["<h1>Report</h1>"]));
  const access = new AbortController();
  const item = {
    id: "grant",
    name: "shared.html",
    mime: "text/html",
    size: 15,
    recipient_name: "customer",
    owner_name: "owner",
    version: 3,
    pinned: true,
  };
  render(
    <TooltipProvider>
      <PersonalFileDetails
        item={item}
        close={vi.fn()}
        upload={vi.fn()}
        busy={false}
        sharingDisabled={false}
        access={access.signal}
      />
    </TooltipProvider>,
  );
  expect((await screen.findByTitle("shared.html")).getAttribute("srcdoc")).toContain("Report");
  expect(host.personal).toHaveBeenCalledWith(item, 3, expect.any(AbortSignal));
  act(() => access.abort());
  expect(document.querySelector("iframe")).toBeNull();
  expect(screen.queryByRole("radio", { name: "Source" })).toBeNull();
  expect(host.get).not.toHaveBeenCalled();
});
