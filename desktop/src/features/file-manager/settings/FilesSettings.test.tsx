import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, refuse, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
const picking = vi.hoisted(() => ({ pickPaths: vi.fn(async () => [] as string[]) }));
vi.mock("@/shared/lib/filePick", () => picking);
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({
    label,
    description,
    children,
  }: {
    label: string;
    description?: string;
    children: ReactNode;
  }) => (
    <div>
      <span>{label}</span>
      {description ? <span>{description}</span> : null}
      {children}
    </div>
  ),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: ({
    value,
    options,
    onValueChange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    onValueChange(value: string): void;
  }) => (
    <select
      aria-label="Choice"
      value={value}
      onChange={(event) => onValueChange(event.target.value)}
    >
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
  SwitchControl: ({
    checked,
    disabled,
    onChange,
  }: {
    checked: boolean;
    disabled?: boolean;
    onChange(on: boolean): void;
  }) => (
    <input
      type="checkbox"
      aria-label="Toggle"
      checked={checked}
      disabled={disabled}
      onChange={(event) => onChange(event.target.checked)}
    />
  ),
}));

import { FilesBackupsSection, FilesVersionsSection } from "./FilesKeepingSections";
import type { SettingsContentProps } from "@/features/settings";

const show = (node: ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );
const props: SettingsContentProps = {
  document: {},
  launchOnLogin: null,
  working: false,
  onSettingChange: vi.fn(),
  onLoad: vi.fn(async () => undefined),
  onShortcutChange: vi.fn(async () => undefined),
  onShortcutReassign: vi.fn(async () => undefined),
  onResetShortcuts: vi.fn(async () => undefined),
  shortcuts: null,
  app: null,
};
const GB = 1024 * 1024 * 1024;

beforeEach(() => {
  resetNative();
  picking.pickPaths.mockReset();
  picking.pickPaths.mockResolvedValue([]);
});
afterEach(cleanup);

describe("versions setting", () => {
  it("sets how much room earlier versions may take", async () => {
    answer("files_set_versions_limit", undefined);
    show(<FilesVersionsSection {...props} />);
    const choice = screen.getByRole("combobox", { name: "Choice" });
    fireEvent.change(choice, { target: { value: "25" } });
    await waitFor(() => expect((choice as HTMLSelectElement).value).toBe("25"));
    fireEvent.change(choice, { target: { value: "none" } });
    await waitFor(() => expect((choice as HTMLSelectElement).value).toBe("none"));
    expect(sent("files_set_versions_limit")).toEqual([{ bytes: 25 * GB }, { bytes: null }]);
    refuse("files_set_versions_limit", "");
    fireEvent.change(choice, { target: { value: "1" } });
    expect(await screen.findByText("The size couldn't be changed. Try again.")).toBeTruthy();
  });
});

describe("backups", () => {
  const settings = { folder: "/Volumes/Backup/Misty", daily: false, versions: false, lastAt: null };

  it("shows no made-up settings when they can't be read", async () => {
    answer("files_backup_settings", () => {
      throw "The settings are locked.";
    });
    show(<FilesBackupsSection {...props} />);
    expect(await screen.findByText("The settings are locked.")).toBeTruthy();
    expect(screen.queryByRole("switch")).toBeNull();
    answer("files_backup_settings", settings);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("button", { name: "Misty" })).toBeTruthy();
  });

  it("chooses where backups go and backs up now", async () => {
    answer("files_backup_settings", { ...settings, folder: null });
    answer("files_set_backup_settings", (args: Record<string, unknown>) => args.settings);
    answer("files_back_up_now", "/Volumes/Backup/Misty/1.zip");
    picking.pickPaths.mockResolvedValueOnce(["/Volumes/Backup/Misty"]);
    show(<FilesBackupsSection {...props} />);
    expect(screen.getByRole("status", { name: "Back up to" })).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Choose folder" }));
    expect(await screen.findByRole("button", { name: "Misty" })).toBeTruthy();
    const [daily, versions] = screen.getAllByRole("checkbox", { name: "Toggle" });
    fireEvent.click(daily);
    await waitFor(() => expect((daily as HTMLInputElement).checked).toBe(true));
    fireEvent.click(versions);
    await waitFor(() => expect((versions as HTMLInputElement).checked).toBe(true));
    answer("files_backup_settings", {
      ...settings,
      daily: true,
      versions: true,
      lastAt: Date.UTC(2026, 2, 3),
    });
    fireEvent.click(screen.getByRole("button", { name: "Back up" }));
    expect(await screen.findByText("Misty's data is backed up.")).toBeTruthy();
    expect(screen.getByText(/^Last backed up/)).toBeTruthy();
    expect(sent("files_set_backup_settings").at(-1)).toEqual({
      settings: { folder: "/Volumes/Backup/Misty", daily: true, versions: true, lastAt: null },
    });
  });

  it("restores from a picked backup after asking", async () => {
    answer("files_backup_settings", settings);
    answer("files_restore_backup", undefined);
    picking.pickPaths.mockResolvedValueOnce(["/Volumes/Backup/Misty/1.zip"]);
    show(<FilesBackupsSection {...props} />);
    fireEvent.click(await screen.findByRole("button", { name: "Restore" }));
    expect(await screen.findByText("Restore from this backup?")).toBeTruthy();
    const restores = screen.getAllByRole("button", { name: "Restore" });
    fireEvent.click(restores[restores.length - 1]);
    expect(await screen.findByText("The backup is put back when Misty starts again.")).toBeTruthy();
    expect(sent("files_restore_backup")).toEqual([{ path: "/Volumes/Backup/Misty/1.zip" }]);
  });

  it("says when a backup or a change fails", async () => {
    refuse("files_backup_settings", "");
    show(<FilesBackupsSection {...props} />);
    expect(await screen.findByText("The backup settings couldn't be read")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Choose folder" })).toBeNull();
    answer("files_backup_settings", settings);
    refuse("files_back_up_now", "disk full");
    refuse("files_set_backup_settings", "read only");
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    fireEvent.click(await screen.findByRole("button", { name: "Back up" }));
    expect(await screen.findByText("disk full")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("checkbox", { name: "Toggle" })[0]);
    expect(await screen.findByText("read only")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(screen.queryByText("Restore from this backup?")).toBeNull();
  });
});
