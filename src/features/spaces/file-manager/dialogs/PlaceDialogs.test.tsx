import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Source } from "@/features/files";
import { answer, refuse, resetNative, sent } from "@/features/spaces/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("@/features/spaces/file-manager/tests/native")).invoke,
}));
vi.mock("@/features/agents", () => import("@/features/spaces/file-manager/tests/agents"));
const links = vi.hoisted(() => ({ openSystemExternalLink: vi.fn(async () => undefined) }));
vi.mock("@/shared/platform/open_external_link", () => links);

import { AddLocationDialog } from "./AddLocationDialog";
import { CopiesDialog } from "./CopiesDialog";
import { EverywhereDuplicatesDialog } from "./EverywhereDuplicatesDialog";
import { KeepCopyDialog } from "./KeepCopyDialog";
import { LendToAgentDialog } from "./LendToAgentDialog";
import { SpeedDialog } from "./SpeedDialog";

const source = (id: string, name: string, origin: Source["origin"]): Source => ({
  id,
  kind: "folder",
  name,
  origin,
  contents: false,
  shared: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});
const photos = source("p", "Photos", { type: "local", path: "/Users/me/Photos" });
const bucket = source("b", "Bucket", {
  type: "cloud",
  service: "s3",
  account: "acct",
  root: "",
  options: {},
});
const laptop = source("c", "Laptop", {
  type: "computer",
  device: "d",
  device_name: "Laptop",
  source: "x",
  root: "/",
});

const show = (node: ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );
const button = (name: string | RegExp) => screen.getByRole("button", { name });
const lastButton = (name: string) => {
  const all = screen.getAllByRole("button", { name });
  return all[all.length - 1];
};

async function choose(field: string, option: string) {
  const trigger = screen.getByRole("combobox", { name: field });
  fireEvent.keyDown(trigger, { key: "Enter" });
  const listbox = await screen.findByRole("listbox");
  fireEvent.click(within(listbox).getByRole("option", { name: option }));
}

beforeAll(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  Element.prototype.hasPointerCapture ??= () => false;
  Element.prototype.releasePointerCapture ??= () => undefined;
});
beforeEach(() => {
  resetNative();
  links.openSystemExternalLink.mockClear();
});
afterEach(cleanup);

describe("AddLocationDialog", () => {
  it("adds a folder on this computer, asking for its path first", async () => {
    answer("sources_add_folder", photos);
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(button("Add"));
    expect(await screen.findByText("Write the folder's full path.")).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("/Volumes/Share"), {
      target: { value: " /Volumes/Share " },
    });
    fireEvent.click(screen.getByRole("switch"));
    fireEvent.click(button("Add"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_add_folder")).toEqual([{ path: "/Volumes/Share", contents: true }]);
  });

  it("says when a folder can't be added", async () => {
    refuse("sources_add_folder", "not a folder");
    show(<AddLocationDialog onClose={vi.fn()} />);
    fireEvent.change(screen.getByPlaceholderText("/Volumes/Share"), { target: { value: "/x" } });
    fireEvent.click(button("Add"));
    expect(await screen.findByText("not a folder")).toBeTruthy();
  });

  it("adds cloud storage once its fields are filled in, keeping keys apart", async () => {
    answer("sources_cloud_offered", ["gdrive"]);
    answer("sources_add_cloud", bucket);
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await screen.findByLabelText("Bucket");
    fireEvent.click(button("Add"));
    expect(await screen.findByText("Fill in bucket.")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Bucket"), { target: { value: "media" } });
    fireEvent.change(screen.getByLabelText("Access key"), { target: { value: "AK" } });
    fireEvent.change(screen.getByLabelText("Secret key"), { target: { value: "SK" } });
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Media" } });
    fireEvent.click(button("Add"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_add_cloud")).toEqual([
      {
        request: {
          service: "s3",
          name: "Media",
          root: "",
          options: { bucket: "media" },
          secrets: { access_key_id: "AK", secret_access_key: "SK" },
          contents: false,
        },
      },
    ]);
  });

  it("signs in to a cloud drive in the browser", async () => {
    answer("sources_cloud_offered", ["gdrive"]);
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await waitFor(() => expect(sent("sources_cloud_offered")).toHaveLength(1));
    await choose("Storage", "Google Drive");
    fireEvent.click(button("Sign in"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(links.openSystemExternalLink).toHaveBeenCalledWith("https://accounts.example/sign-in");
    expect(sent("sources_cloud_sign_in")[0]).toEqual({
      request: { service: "gdrive", name: "Google Drive", root: "", contents: false },
    });
  });

  it("asks before trusting a new SFTP server and refuses a changed one", async () => {
    answer("sources_cloud_offered", []);
    answer("sources_sftp_server_key", {
      host: "nas.local",
      port: 2222,
      algorithm: "ssh-ed25519",
      fingerprint: "SHA256:abc",
      key: "AAAA",
      standing: "unknown",
    });
    answer("sources_add_cloud", bucket);
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await choose("Storage", "SFTP (a NAS or server)");
    fireEvent.change(screen.getByLabelText("Address"), {
      target: { value: "ssh://nas.local:2222" },
    });
    fireEvent.change(screen.getByLabelText("User"), { target: { value: "me" } });
    fireEvent.click(button("Add"));
    expect(await screen.findByText("Trust nas.local:2222?")).toBeTruthy();
    expect(screen.getByText("SHA256:abc")).toBeTruthy();
    fireEvent.click(button("Trust"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_sftp_trust")).toEqual([{ host: "nas.local", port: 2222, key: "AAAA" }]);
    cleanup();
    answer("sources_sftp_server_key", { host: "nas.local", port: 22, standing: "changed" });
    show(<AddLocationDialog onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await choose("Storage", "SFTP (a NAS or server)");
    fireEvent.change(screen.getByLabelText("Address"), { target: { value: "ssh://nas.local" } });
    fireEvent.change(screen.getByLabelText("User"), { target: { value: "me" } });
    fireEvent.click(button("Add"));
    expect(await screen.findByText(/isn't the one this computer knows/)).toBeTruthy();
  });

  it("adds a place another computer shares", async () => {
    answer("computers_list", [
      {
        device: "d1",
        name: "Studio",
        online: true,
        sources: [{ id: "s1", name: "Music", kind: "folder", records: 1 }],
      },
      { device: "d2", name: "Old", online: false, sources: [] },
    ]);
    answer("computers_add_source", photos);
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Another computer" }));
    expect(await screen.findByText("Studio")).toBeTruthy();
    fireEvent.click(button("Add"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("computers_add_source")).toEqual([
      { device: "d1", source: "s1", name: "Music on Studio" },
    ]);
  });

  it("says when no other computer shares anything or none can be reached", async () => {
    answer("computers_list", [{ device: "d2", name: "Old", online: false, sources: [] }]);
    show(<AddLocationDialog onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Another computer" }));
    expect(await screen.findByText("Nothing shared yet")).toBeTruthy();
    cleanup();
    refuse("computers_list", "");
    show(<AddLocationDialog onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("radio", { name: "Another computer" }));
    expect(await screen.findByText("Your other computers couldn't be reached.")).toBeTruthy();
  });
});

describe("KeepCopyDialog", () => {
  const rule = (more: Record<string, unknown>) => ({
    id: "r1",
    fromSource: "p",
    fromPath: "",
    toSource: "b",
    toPath: "backup",
    createdAt: 0,
    lastRun: 5,
    lastCopied: 3,
    lastError: null,
    ...more,
  });

  it("lists the copies kept and sets up a new one", async () => {
    answer("sources_sync_rules", [
      rule({}),
      rule({ id: "r2", toPath: "", lastRun: null }),
      rule({ id: "r3", lastError: "offline" }),
      rule({ id: "r4", lastCopied: 0 }),
      rule({ id: "r5", fromSource: "other" }),
    ]);
    answer("sources_sync_add", rule({ id: "r6" }));
    show(<KeepCopyDialog source={photos} sources={[photos, bucket, laptop]} onClose={vi.fn()} />);
    expect(await screen.findByText("Last brought 3 files up to date")).toBeTruthy();
    expect(screen.getByText("Copying for the first time")).toBeTruthy();
    expect(screen.getByText("offline")).toBeTruthy();
    expect(screen.getByText("Up to date")).toBeTruthy();
    expect(screen.getAllByText("Bucket, backup").length).toBe(3);
    fireEvent.change(screen.getByLabelText("Folder there"), { target: { value: " Pics " } });
    fireEvent.click(button("Keep a copy"));
    await waitFor(() =>
      expect(sent("sources_sync_add")).toEqual([
        { from: "p", fromPath: "", to: "b", toPath: "Pics" },
      ]),
    );
    await waitFor(() => expect(sent("sources_sync_rules")).toHaveLength(2));
  });

  it("says when there's nowhere to keep a copy, or listing fails", async () => {
    answer("sources_sync_rules", []);
    show(<KeepCopyDialog source={photos} sources={[photos, laptop]} onClose={vi.fn()} />);
    expect(await screen.findByText("Nowhere to keep a copy yet")).toBeTruthy();
    cleanup();
    refuse("sources_sync_rules", "");
    show(<KeepCopyDialog source={photos} sources={[photos]} onClose={vi.fn()} />);
    expect(await screen.findByText("Copies couldn't be listed.")).toBeTruthy();
    answer("sources_sync_rules", []);
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("Nowhere to keep a copy yet")).toBeTruthy();
  });

  it("shows why a copy couldn't be set up", async () => {
    answer("sources_sync_rules", []);
    refuse("sources_sync_add", "loop");
    show(<KeepCopyDialog source={photos} sources={[photos, bucket]} onClose={vi.fn()} />);
    await screen.findByLabelText("Folder there");
    fireEvent.click(button("Keep a copy"));
    expect(await screen.findByText("loop")).toBeTruthy();
  });
});

describe("CopiesDialog", () => {
  it("counts files kept elsewhere and lists those only here", async () => {
    answer("sources_copies", {
      places: [
        {
          source: "p",
          name: "Photos",
          files: 10,
          checked: 8,
          elsewhere: 6,
          alone: 2,
          aloneBytes: 3000,
        },
      ],
      onlyHere: [
        { source: "p", sourceName: "Photos", path: "2026/a.jpg", size: 1000 },
        { source: "p", sourceName: "Photos", path: "b.jpg", size: 2000 },
      ],
    });
    show(<CopiesDialog source={photos} onClose={vi.fn()} />);
    expect(await screen.findByText("Kept somewhere else too")).toBeTruthy();
    expect(screen.getByText("6 files")).toBeTruthy();
    expect(screen.getByText("Not checked yet")).toBeTruthy();
    expect(screen.getByText("a.jpg")).toBeTruthy();
    expect(sent("sources_copies")).toEqual([{ id: "p" }]);
  });

  it("says when nothing is only here, and tries again after a failure", async () => {
    refuse("sources_copies", "");
    show(<CopiesDialog source={photos} onClose={vi.fn()} />);
    expect(await screen.findByText("Copies couldn't be checked.")).toBeTruthy();
    answer("sources_copies", {
      places: [
        {
          source: "p",
          name: "Photos",
          files: 1,
          checked: 1,
          elsewhere: 1,
          alone: 0,
          aloneBytes: 0,
        },
      ],
      onlyHere: [],
    });
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("Nothing is only here")).toBeTruthy();
  });
});

describe("EverywhereDuplicatesDialog", () => {
  const sets = [
    {
      contentId: "c1",
      size: 2000,
      copies: [
        { source: "p", sourceName: "Photos", path: "a.jpg", size: 2000 },
        { source: "b", sourceName: "Bucket", path: "old/a.jpg", size: 2000 },
        { source: "c", sourceName: "Laptop", path: "a.jpg", size: 2000 },
      ],
    },
  ];

  it("moves picked copies to the Trash, keeping one", async () => {
    answer("sources_duplicates", sets);
    answer("sources_trash_duplicates", []);
    const onClose = vi.fn();
    show(<EverywhereDuplicatesDialog sources={[photos, bucket, laptop]} onClose={onClose} />);
    const boxes = await screen.findAllByRole("checkbox", { name: "Move a.jpg to the Trash" });
    expect(boxes).toHaveLength(2);
    fireEvent.click(boxes[1]);
    fireEvent.click(button("Move 1 item to Trash"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_trash_duplicates")).toEqual([
      { keep: { source: "p", path: "a.jpg" }, remove: [{ source: "b", path: "old/a.jpg" }] },
    ]);
  });

  it("keeps one copy when every copy is picked, and says what was refused", async () => {
    const two = [{ ...sets[0], copies: sets[0].copies.slice(0, 2) }];
    answer("sources_duplicates", two);
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={vi.fn()} />);
    const boxes = await screen.findAllByRole("checkbox", { name: "Move a.jpg to the Trash" });
    fireEvent.click(boxes[0]);
    fireEvent.click(boxes[1]);
    fireEvent.click(boxes[1]);
    fireEvent.click(boxes[1]);
    fireEvent.click(button("Move 2 items to Trash"));
    expect(await screen.findByText("Every copy of a.jpg was picked, so one is kept.")).toBeTruthy();
    cleanup();
    answer("sources_trash_duplicates", [{ path: "a.jpg", error: "locked" }]);
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={vi.fn()} />);
    fireEvent.click((await screen.findAllByRole("checkbox"))[0]);
    fireEvent.click(button("Move 1 item to Trash"));
    expect(await screen.findByText("locked")).toBeTruthy();
  });

  it("says when nothing is kept twice or the search fails", async () => {
    refuse("sources_duplicates", "");
    show(<EverywhereDuplicatesDialog sources={[]} onClose={vi.fn()} />);
    expect(await screen.findByText("Duplicates couldn't be found.")).toBeTruthy();
    answer("sources_duplicates", []);
    fireEvent.click(button("Try again"));
    expect(await screen.findByText("No duplicates")).toBeTruthy();
  });
});

describe("SpeedDialog", () => {
  it("measures a drive's speed", async () => {
    answer("op:files.speed_test", { writeMbps: 412.4, readMbps: 980.6 });
    const onClose = vi.fn();
    show(<SpeedDialog path="/Volumes/USB" name="USB" onClose={onClose} />);
    expect(await screen.findByText("412 MB/s")).toBeTruthy();
    expect(screen.getByText("981 MB/s")).toBeTruthy();
    fireEvent.click(lastButton("Close"));
    expect(onClose).toHaveBeenCalled();
  });

  it("says when the speed can't be measured", async () => {
    refuse("op:files.speed_test", "");
    show(<SpeedDialog path="/Volumes/USB" name="USB" onClose={vi.fn()} />);
    expect(await screen.findByText("The speed couldn't be measured.")).toBeTruthy();
  });
});

describe("LendToAgentDialog", () => {
  it("asks for an agent, then lends the folder for the chosen time", async () => {
    answer("agent_file_grant_create", {});
    const onClose = vi.fn();
    show(<LendToAgentDialog path="/Users/me/Docs" onClose={onClose} />);
    fireEvent.click(button("Lend"));
    expect(await screen.findByText("Pick an agent first.")).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Read and change" }));
    fireEvent.click(screen.getByText("Pick an agent").closest("button") as HTMLElement);
    fireEvent.click(await screen.findByRole("option", { name: "Scout" }));
    await choose("How long", "For 30 days");
    fireEvent.click(button("Lend"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("agent_file_grant_create")).toEqual([
      {
        request: {
          agentId: "a1",
          path: "/Users/me/Docs",
          writes: true,
          standing: true,
          minutes: undefined,
        },
      },
    ]);
  });

  it("says when the folder can't be lent", async () => {
    refuse("agent_file_grant_create", "");
    show(<LendToAgentDialog path="/Users/me/Docs" onClose={vi.fn()} />);
    fireEvent.click(screen.getByText("Pick an agent").closest("button") as HTMLElement);
    fireEvent.click(await screen.findByRole("option", { name: "Scout" }));
    fireEvent.click(button("Lend"));
    expect(await screen.findByText("The folder couldn't be lent.")).toBeTruthy();
  });
});
