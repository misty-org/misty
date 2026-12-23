import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, emit, refuseThere, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/native/invoke", async () => ({ invoke: (await import("./tests/native")).invoke }));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tests/native")).webview.getCurrentWebview().listen,
}));

import { useRemoteDevicesStore, useUserStore } from "@/features/account";
import { FilePreview } from "./FilePreview";
import { computerItem } from "./model";
import { entry, page, readyFiles, row } from "./tests/FilesPageSetup";

const device = (id: string, name: string, more: object = {}) => ({
  id,
  name,
  platform: "macos",
  online: true,
  remote_control: true,
  is_main: false,
  ...more,
});
const devices = [
  device("own", "This Mac"),
  device("studio", "Studio Mac"),
  device("old", "Old PC", { platform: "windows", online: false }),
  device("office", "Office PC", { remote_control: false }),
  device("phone", "My iPhone", { platform: "ios" }),
];
const load = useRemoteDevicesStore.getState().load;

beforeEach(() => {
  readyFiles();
  answer("server_device", { id: "own", name: "This Mac" });
  answer("on:files.hello", {
    name: "Studio Mac",
    platform: "macos",
    home: "/Users/me",
    places: [{ name: "Files of me", path: "/Users/me", kind: "home" }],
  });
  answer("on:files.list", {
    path: "/Users/me",
    entries: [
      entry("/Users/me/Work", { kind: "folder" }),
      entry("/Users/me/plan.txt"),
      entry("/Users/me/photo.png"),
    ],
    truncated: false,
  });
  answer("on:files.thumbnail", { mime: "image/png", data: "AAAA" });
  useUserStore.setState({ accountId: "me" });
  useRemoteDevicesStore.setState({ devices, load: async () => devices });
});
afterEach(() => {
  cleanup();
  useUserStore.setState({ accountId: "" });
  useRemoteDevicesStore.setState({ devices: [], load });
});

async function openStudio() {
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Studio Mac" }));
  await screen.findAllByText("Files of me");
  fireEvent.click(row("Files of me"), { detail: 2 });
  await screen.findAllByText("plan.txt");
}

describe("the person's other computers in Files", () => {
  it("lists them in the sidebar with what is in the way", async () => {
    page();
    const places = await screen.findByRole("navigation", { name: "Places" });
    await within(places).findByText("Studio Mac");
    expect(within(places).getByRole("button", { name: /^Old PC/ }).textContent).toContain(
      "Offline",
    );
    expect(within(places).getByRole("button", { name: /^Office PC/ }).textContent).toContain(
      "Remote control off",
    );
    expect(within(places).queryByText("This Mac")).toBeNull();
    expect(within(places).queryByText("My iPhone")).toBeNull();
  });

  it("says what is wrong, and shows the files once that computer is back", async () => {
    refuseThere("on:files.hello", "asleep", "Old PC is asleep or offline.");
    page();
    fireEvent.click(await screen.findByRole("button", { name: /^Old PC/ }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Old PC is asleep or offline.");
    expect(within(alert).getAllByRole("button")).toHaveLength(1);
    expect(within(alert).getByRole("button", { name: "Try again" })).toBeTruthy();
    answer("on:files.hello", {
      name: "Old PC",
      platform: "windows",
      home: "C:\\Users\\me",
      places: [{ name: "Files of me", path: "C:\\Users\\me", kind: "home" }],
    });
    act(() => useRemoteDevicesStore.getState().applyPresence("old", true, true));
    expect(await screen.findAllByText("Files of me")).not.toHaveLength(0);
  });

  it("offers for a file there only what that computer can do", async () => {
    await openStudio();
    fireEvent.contextMenu(row("plan.txt"));
    const menu = await screen.findByRole("menu");
    const labels = within(menu)
      .getAllByRole("menuitem")
      .map((item) => item.textContent ?? "");
    const has = (label: string) => labels.some((text) => text.startsWith(label));
    for (const label of ["Quick Look", "Get info", "Rename", "Duplicate", "Copy", "Move to Trash"])
      expect([label, has(label)]).toEqual([label, true]);
    for (const label of ["Open", "Tags", "Star", "Add to album", "Share", "Compress", "Delete"])
      expect([label, has(label)]).toEqual([label, false]);
  });
});

describe("looking at a file of another computer", () => {
  const picture = computerItem("studio", entry("/x/photo.png", { size: 1000 }));

  it("fetches it with its progress, and removes the copy after", async () => {
    let arrive: (got: { path: string }) => void = () => undefined;
    answer("files_fetch", () => new Promise((resolve) => (arrive = resolve)));
    const { unmount } = render(<FilePreview item={picture} />);
    await screen.findByText("Fetching photo.png");
    const [{ opId, ...asked }] = sent("files_fetch");
    expect(asked).toEqual({ device: "studio", path: "/x/photo.png" });
    act(() =>
      emit("files://progress", {
        opId,
        jobId: "j",
        label: "Copying",
        status: "running",
        doneBytes: 500,
        totalBytes: 1000,
      }),
    );
    expect(await screen.findByText(/^500 .* of /)).toBeTruthy();
    await act(async () => arrive({ path: "/tmp/misty-previews/1/photo.png" }));
    await waitFor(() => expect(screen.queryByText("Fetching photo.png")).toBeNull());
    unmount();
    expect(sent("files_fetch_done")).toEqual([{ path: "/tmp/misty-previews/1/photo.png" }]);
    expect(sent("files_cancel")).toEqual([]);
  });

  it("stops the fetch when it is closed before the file came", async () => {
    answer("files_fetch", () => new Promise(() => undefined));
    const { unmount } = render(<FilePreview item={picture} />);
    await screen.findByText("Fetching photo.png");
    unmount();
    expect(sent("files_cancel")).toEqual([{ opId: sent("files_fetch")[0].opId }]);
  });

  it("shows only that computer's small picture beside the list", async () => {
    const { container } = render(<FilePreview item={picture} compact />);
    await waitFor(() =>
      expect(container.querySelector("img")?.getAttribute("src")).toBe(
        "data:image/png;base64,AAAA",
      ),
    );
    expect(sent("files_fetch")).toEqual([]);
  });

  it("reads the start of a text file without fetching it", async () => {
    answer("on:files.read_head", { text: "hello there", truncated: false, binary: false });
    render(<FilePreview item={computerItem("studio", entry("/x/plan.txt"))} />);
    expect(await screen.findByText(/hello there/)).toBeTruthy();
    expect(sent("on:files.read_head")[0]).toMatchObject({ device: "studio", path: "/x/plan.txt" });
    expect(sent("files_fetch")).toEqual([]);
  });
});
