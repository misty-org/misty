import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, emit, flush, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (row: { label: string; description?: ReactNode; children: ReactNode }) => (
    <div>
      <span>{row.label}</span>
      <span>{row.description}</span>
      {row.children}
    </div>
  ),
  useSettingsSectionAction: (action: { label: string; disabled?: boolean; onSelect(): void }) => {
    heading.action = action;
  },
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  TextControl: ({ value, onCommit }: { value: string; onCommit(value: string): void }) => (
    <input
      aria-label="Client ID"
      defaultValue={value}
      onBlur={(event) => onCommit(event.target.value)}
    />
  ),
}));

vi.mock("@/shared/platform/open_external_link", () => ({
  openSystemExternalLink: vi.fn(async () => undefined),
}));

const heading = vi.hoisted(() => ({
  action: null as { label: string; disabled?: boolean; onSelect(): void } | null,
}));

import type { SettingsContentProps } from "@/features/settings";
import { FilesAccessSection } from "./FilesAccessSection";
import {
  FilesDropboxSection,
  FilesGoogleDriveSection,
  FilesSftpSection,
} from "./FilesProviderSections";
import { useLeftOutStore } from "./left_out";
import { forgetFailedSignIn } from "./sign_ins";

const props = { working: false } as SettingsContentProps;
const show = (node: ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );

const account = (id: string, service: string) => ({
  id,
  name: `${service} files`,
  kind: "cloud",
  origin: { type: "cloud", service, account: "me@example.com", root: "" },
  availability: "live",
  writable: true,
  contents: false,
  versions: false,
});
const noClients = {
  gdriveClientId: "",
  gdriveSecretSaved: false,
  onedriveClientId: "",
  dropboxClientId: "",
};

beforeEach(() => {
  resetNative();
  heading.action = null;
  forgetFailedSignIn();
  useLeftOutStore.setState({ bySource: {} });
  answer("sources_places", { sources: [], volumes: [] });
  answer("files_cloud_clients", noClients);
  answer("files_devices", []);
});
afterEach(cleanup);

describe("access to this computer", () => {
  it("allows access and turns it off again", async () => {
    answer("files_grant_status", "off");
    answer("files_grant", "on");
    show(<FilesAccessSection {...props} />);
    fireEvent.click(await screen.findByRole("button", { name: "Allow access" }));
    fireEvent.click(await screen.findByRole("button", { name: "Turn off" }));
    expect(await screen.findByRole("button", { name: "Allow access" })).toBeTruthy();
    expect(sent("files_grant_revoke")).toHaveLength(1);
  });

  it("lists what was answered for each device, and changes or removes it", async () => {
    let answers = [
      { device: "phone", name: "iPhone", allowed: true, at: 2 },
      { device: "studio", name: "Studio", allowed: false, at: 1 },
    ];
    answer("files_grant_status", "on");
    answer("files_devices", () => answers);
    answer("files_device_refuse", () => {
      answers = answers.map((each) => ({ ...each, allowed: false }));
    });
    answer("files_device_allow", () => true);
    answer("files_device_forget", () => {
      answers = answers.filter(({ device }) => device !== "studio");
    });
    show(<FilesAccessSection {...props} />);
    fireEvent.click(await screen.findByRole("button", { name: "Don't allow iPhone" }));
    expect(await screen.findByRole("button", { name: "Allow iPhone" })).toBeTruthy();
    expect(sent("files_device_refuse")).toEqual([{ device: "phone" }]);

    fireEvent.click(screen.getByRole("button", { name: "Remove Studio" }));
    await waitFor(() => expect(screen.queryByText("Studio")).toBeNull());

    // Misty asks in the system's own dialog, so what was said there is read back.
    answers = [{ device: "phone", name: "iPhone", allowed: true, at: 3 }];
    fireEvent.click(screen.getByRole("button", { name: "Allow iPhone" }));
    expect(await screen.findByRole("button", { name: "Don't allow iPhone" })).toBeTruthy();

    answers = [];
    emit("files://devices", null);
    expect(await screen.findByText(/None has asked yet/)).toBeTruthy();
  });

  it("says when the devices can't be listed or changed, and lists none while Files is off", async () => {
    answer("files_grant_status", "on");
    refuse("files_devices", "Sign in to Misty to see your devices.");
    show(<FilesAccessSection {...props} />);
    expect(await screen.findByText("Sign in to Misty to see your devices.")).toBeTruthy();
    answer("files_devices", [{ device: "phone", name: "iPhone", allowed: false, at: 1 }]);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    refuse("files_device_allow", "Answer the question that is already open first.");
    fireEvent.click(await screen.findByRole("button", { name: "Allow iPhone" }));
    expect(await screen.findByText(/already open first/)).toBeTruthy();

    cleanup();
    answer("files_grant_status", "off");
    show(<FilesAccessSection {...props} />);
    await screen.findByRole("button", { name: "Allow access" });
    expect(screen.queryByText("Your other devices")).toBeNull();
  });

  it("offers Full Disk Access while macOS still keeps folders closed", async () => {
    answer("files_grant_status", "system");
    show(<FilesAccessSection {...props} />);
    fireEvent.click(await screen.findByRole("button", { name: "Open Full Disk Access" }));
    expect(sent("files_full_disk_settings")).toHaveLength(1);
    expect(screen.getByRole("button", { name: "Turn off" })).toBeTruthy();
  });
});

describe("provider accounts", () => {
  it("waits for the client ID before it offers to sign in", async () => {
    answer("files_set_cloud_clients", { ...noClients, gdriveClientId: "id-1" });
    show(<FilesGoogleDriveSection {...props} />);
    const field = await screen.findByRole("textbox", { name: "Client ID" });
    expect(heading.action).toMatchObject({ label: "Sign in", disabled: true });
    fireEvent.change(field, { target: { value: " id-1 " } });
    fireEvent.blur(field);
    await waitFor(() => expect(heading.action?.disabled).toBe(false));
    expect(sent("files_set_cloud_clients")).toEqual([{ clients: { gdriveClientId: "id-1" } }]);
  });

  it("saves the Google secret by itself and never shows it again", async () => {
    answer("files_set_cloud_clients", { ...noClients, gdriveSecretSaved: true });
    const { container } = show(<FilesGoogleDriveSection {...props} />);
    const field = await screen.findByLabelText("Google client secret");
    fireEvent.change(field, { target: { value: "hush" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(await screen.findByText("Saved in keychain")).toBeTruthy();
    expect(sent("files_set_cloud_clients")).toEqual([{ clients: { gdriveClientSecret: "hush" } }]);
    expect(container.innerHTML).not.toContain("hush");
  });

  it("lists only its own accounts and signs out after asking", async () => {
    answer("sources_places", {
      sources: [account("g", "gdrive"), account("d", "dropbox")],
      volumes: [],
    });
    answer("sources_remove", undefined);
    show(<FilesGoogleDriveSection {...props} />);
    expect(await screen.findByText("gdrive files")).toBeTruthy();
    expect(screen.queryByText("dropbox files")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    expect(await screen.findByText("Sign out of gdrive files?")).toBeTruthy();
    expect(sent("sources_remove")).toEqual([]);
    answer("sources_places", { sources: [], volumes: [] });
    const buttons = screen.getAllByRole("button", { name: "Sign out", hidden: true });
    fireEvent.click(buttons[buttons.length - 1]);
    expect(await screen.findByText("Not signed in")).toBeTruthy();
    expect(sent("sources_remove")).toEqual([{ id: "g" }]);
  });

  it("follows accounts added elsewhere, and adds one from its own form", async () => {
    show(<FilesSftpSection {...props} />);
    expect(await screen.findByText("Nothing added yet")).toBeTruthy();
    answer("sources_places", { sources: [account("s", "sftp")], volumes: [] });
    emit("sources://changed", null);
    expect(await screen.findByText("sftp files")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Change" }));
    expect(await screen.findByText("Change sftp files")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(heading.action).toMatchObject({ label: "Add", disabled: false });
  });

  it("says why a sign-in failed in the browser, only where it was started", async () => {
    answer("files_cloud_clients", {
      ...noClients,
      gdriveClientId: "id-1",
      dropboxClientId: "id-2",
    });
    answer("sources_cloud_sign_in", "https://accounts.example/sign-in");
    show(<FilesGoogleDriveSection {...props} />);
    await waitFor(() => expect(heading.action?.disabled).toBe(false));
    act(() => heading.action?.onSelect());
    fireEvent.click(await screen.findByRole("button", { name: "Sign in" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    act(() => emit("sources://sign-in-failed", { service: "gdrive", error: "Access was denied." }));
    expect(await screen.findByText("Access was denied.")).toBeTruthy();
    expect(screen.getByText("Signing in to Google Drive didn't finish")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    fireEvent.click(await screen.findByRole("button", { name: "Sign in" }));
    await waitFor(() => expect(screen.queryByText("Access was denied.")).toBeNull());
    act(() => emit("sources://sign-in-failed", { service: "gdrive", error: "Access was denied." }));
    cleanup();
    show(<FilesDropboxSection {...props} />);
    await flush();
    expect(screen.queryByText("Access was denied.")).toBeNull();
  });

  it("names the folders a listing left out and how to fix it", async () => {
    answer("sources_places", { sources: [account("g", "gdrive")], volumes: [] });
    answer("sources_rescan", null);
    show(<FilesGoogleDriveSection {...props} />);
    await screen.findByText("gdrive files");
    act(() =>
      emit("jobs://event", {
        kind: "sources.list",
        label: "Listing gdrive files",
        status: "completed",
        output: {
          source: "g",
          listed: 4,
          leftOut: [{ path: "Work/Plans", why: "same-name" }],
        },
      }),
    );
    expect(await screen.findByText(/Not listed: Work\/Plans\. Rename one/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Look again" }));
    await waitFor(() => expect(sent("sources_rescan")).toEqual([{ id: "g" }]));
  });

  it("offers to look again when the accounts can't be listed", async () => {
    refuse("sources_places", "locked");
    show(<FilesSftpSection {...props} />);
    expect(await screen.findByText("locked")).toBeTruthy();
    answer("sources_places", { sources: [], volumes: [] });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Nothing added yet")).toBeTruthy();
  });
});
