import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";
import type { ReactNode } from "react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { Source } from "@/features/file-access";
import type { AddedStorage } from "@/features/file-manager/settings/storageServices";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
const links = vi.hoisted(() => ({ openSystemExternalLink: vi.fn(async () => undefined) }));
vi.mock("@/shared/platform/openExternalLink", () => links);

import { AddLocationDialog } from "./AddLocationDialog";
import { CopiesDialog } from "./CopiesDialog";
import { EverywhereDuplicatesDialog } from "./EverywhereDuplicatesDialog";
import { KeepCopyDialog } from "./KeepCopyDialog";

const source = (id: string, name: string, origin: Source["origin"]): Source => ({
  id,
  kind: "folder",
  name,
  origin,
  contents: false,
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
const drive = source("c", "Drive", {
  type: "cloud",
  service: "gdrive",
  account: "",
  root: "",
  options: {},
});

const show = (node: ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );
const button = (name: string | RegExp) => screen.getByRole("button", { name });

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

/** The person's own OAuth apps, which signing in to a drive needs. */
const clients = {
  gdriveClientId: "google-app",
  gdriveSecretSaved: true,
  onedriveClientId: "",
  dropboxClientId: "dropbox-app",
};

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
    answer("sources_add_cloud", bucket);
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await choose("Storage", "S3 or S3-compatible");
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

  it("changes an account without showing its keys, and keeps those left empty", async () => {
    const server = source("n", "Server", {
      type: "cloud",
      service: "sftp",
      account: "nas.test",
      root: "/srv",
      options: { endpoint: "nas.test", user: "me", key: "/keys/id" },
    }) as AddedStorage;
    answer("sources_add_cloud", server);
    answer("sources_sftp_server_key", { standing: "known" });
    const onClose = vi.fn();
    show(<AddLocationDialog service="sftp" change={server} onClose={onClose} />);
    expect(screen.getByText("Change Server")).toBeTruthy();
    expect(screen.getByLabelText<HTMLInputElement>("User").value).toBe("me");
    for (const secret of ["Password", "Key passphrase"]) {
      const field = screen.getByLabelText<HTMLInputElement>(secret);
      expect([field.type, field.value]).toEqual(["password", ""]);
      expect(field.placeholder).toBe("Leave empty to keep it");
    }
    fireEvent.change(screen.getByLabelText("Private key file"), { target: { value: "" } });
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "for a test" } });
    fireEvent.click(button("Save"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_add_cloud")).toEqual([
      {
        request: {
          id: "n",
          service: "sftp",
          name: "Server",
          root: "/srv",
          options: { endpoint: "nas.test", user: "me" },
          secrets: { password: "for a test" },
          contents: false,
        },
      },
    ]);
  });

  it("asks for the app's credentials before a sign-in without them", async () => {
    answer("files_cloud_clients", { ...clients, gdriveClientId: "" });
    show(<AddLocationDialog cloudOnly onClose={vi.fn()} />);
    await screen.findByLabelText("Client ID");
    fireEvent.click(button("Sign in"));
    expect(
      await screen.findByText("Enter your Client ID under OAuth app credentials first."),
    ).toBeTruthy();
    expect(sent("sources_cloud_sign_in")).toEqual([]);
  });

  it("signs in to a cloud drive in the browser", async () => {
    answer("files_cloud_clients", clients);
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    const onClose = vi.fn();
    show(<AddLocationDialog onClose={onClose} />);
    fireEvent.click(screen.getByRole("radio", { name: "Cloud or NAS" }));
    await waitFor(() => expect(sent("files_cloud_clients")).toHaveLength(1));
    fireEvent.click(button("Sign in"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(links.openSystemExternalLink).toHaveBeenCalledWith("https://accounts.example/sign-in");
    expect(sent("sources_cloud_sign_in")[0]).toEqual({
      request: { service: "gdrive", name: "Google Drive", root: "", contents: false },
    });
  });

  it("adds an account of one service when Settings asks for it", async () => {
    answer("files_cloud_clients", clients);
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    const onClose = vi.fn();
    show(<AddLocationDialog service="dropbox" onClose={onClose} />);
    expect(screen.getByText("Add Dropbox")).toBeTruthy();
    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByRole("combobox", { name: "Storage" })).toBeNull();
    await waitFor(() => expect(sent("files_cloud_clients")).toHaveLength(1));
    fireEvent.click(button("Sign in"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_cloud_sign_in")[0]).toEqual({
      request: { service: "dropbox", name: "Dropbox", root: "", contents: false },
    });
  });

  it("asks before trusting a new SFTP server and refuses a changed one", async () => {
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
    show(<KeepCopyDialog source={photos} sources={[photos, bucket, drive]} onClose={vi.fn()} />);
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
    show(<KeepCopyDialog source={photos} sources={[photos]} onClose={vi.fn()} />);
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
        { source: "c", sourceName: "Drive", path: "a.jpg", size: 2000 },
      ],
    },
  ];

  it("deletes picked copies by what each place does with them, keeping one", async () => {
    answer("sources_duplicates", sets);
    answer("sources_trash_duplicates", []);
    const onClose = vi.fn();
    // The Drive account was signed out since: its copy is listed, but nothing there can be moved.
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={onClose} />);
    expect(await screen.findByRole("checkbox", { name: "Move a.jpg to the Trash" })).toBeTruthy();
    expect(screen.getAllByRole("checkbox")).toHaveLength(2);
    fireEvent.click(screen.getByRole("checkbox", { name: "Delete a.jpg" }));
    fireEvent.click(button("Delete 1 item"));
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(sent("sources_trash_duplicates")).toEqual([
      { keep: { source: "p", path: "a.jpg" }, remove: [{ source: "b", path: "old/a.jpg" }] },
    ]);
  });

  it("names a drive's own trash", async () => {
    answer("sources_duplicates", sets);
    show(<EverywhereDuplicatesDialog sources={[photos, drive]} onClose={vi.fn()} />);
    fireEvent.click(
      await screen.findByRole("checkbox", { name: "Move a.jpg to the Google Drive trash" }),
    );
    expect(button("Move 1 item to Google Drive trash")).toBeTruthy();
  });

  it("stays as it was when the person says no in the system's question", async () => {
    answer("sources_duplicates", sets);
    refuse("sources_trash_duplicates", "Nothing was deleted.");
    const onClose = vi.fn();
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={onClose} />);
    fireEvent.click(await screen.findByRole("checkbox", { name: "Delete a.jpg" }));
    fireEvent.click(button("Delete 1 item"));
    await waitFor(() => expect(sent("sources_trash_duplicates")).toHaveLength(1));
    await waitFor(() => expect(button("Delete 1 item").hasAttribute("disabled")).toBe(false));
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.queryByText("Nothing was deleted.")).toBeNull();
    expect(sent("sources_duplicates")).toHaveLength(1);
  });

  it("asks before moving a copy here to a Trash closed to Misty", async () => {
    answer("files_grant_status", "system");
    answer("sources_duplicates", sets);
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={vi.fn()} />);
    fireEvent.click(await screen.findByRole("checkbox", { name: "Move a.jpg to the Trash" }));
    fireEvent.click(button("Move 1 item to Trash"));
    await screen.findByText("Misty can't take items back out of the Trash");
    fireEvent.click(button("Cancel"));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(sent("sources_trash_duplicates")).toEqual([]);
  });

  it("keeps one copy when every copy is picked, and says what was refused", async () => {
    const two = [{ ...sets[0], copies: sets[0].copies.slice(0, 2) }];
    answer("sources_duplicates", two);
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={vi.fn()} />);
    const boxes = await screen.findAllByRole("checkbox");
    fireEvent.click(boxes[0]);
    fireEvent.click(boxes[1]);
    fireEvent.click(boxes[1]);
    fireEvent.click(boxes[1]);
    fireEvent.click(button("Delete 2 items"));
    expect(await screen.findByText("Every copy of a.jpg was picked, so one is kept.")).toBeTruthy();
    cleanup();
    answer("sources_trash_duplicates", [{ path: "a.jpg", error: "locked" }]);
    show(<EverywhereDuplicatesDialog sources={[photos, bucket]} onClose={vi.fn()} />);
    fireEvent.click((await screen.findAllByRole("checkbox"))[0]);
    fireEvent.click(button("Move 1 item to Trash"));
    expect(await screen.findByText("locked")).toBeTruthy();
    expect(screen.getAllByRole("checkbox")).toHaveLength(2);
    expect(screen.queryByText("Duplicates couldn't be found")).toBeNull();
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
