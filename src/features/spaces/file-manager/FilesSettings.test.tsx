import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, refuse, resetNative, sent } from "./tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@/features/agents", () => import("./tests/agents"));
const picking = vi.hoisted(() => ({ pickPaths: vi.fn(async () => [] as string[]) }));
vi.mock("@/shared/lib/file_pick", () => picking);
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
  DesktopSettingsRowSkeleton: ({ label }: { label: string }) => <span>{`Waiting: ${label}`}</span>,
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
import { FilesSettingsSection } from "./FilesSettingsSection";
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

describe("thumbnail cache setting", () => {
  it("shows how much the cache holds and changes its limit", async () => {
    answer("files_thumbnail_cache", { limit: 300 * 1024 * 1024, used: 2_000_000 });
    answer("files_set_thumbnail_cache_limit", { limit: 512 * 1024 * 1024, used: 2_000_000 });
    show(<FilesSettingsSection {...props} />);
    expect(await screen.findByText("2.0 MB on this computer now.")).toBeTruthy();
    expect(screen.getByRole("option", { name: "314.6 MB" })).toBeTruthy();
    fireEvent.change(screen.getByRole("combobox", { name: "Choice" }), {
      target: { value: String(512 * 1024 * 1024) },
    });
    await waitFor(() =>
      expect(sent("files_set_thumbnail_cache_limit")).toEqual([{ bytes: 512 * 1024 * 1024 }]),
    );
  });

  it("says when the cache can't be read, tries again, and when the limit can't change", async () => {
    refuse("files_thumbnail_cache", "");
    show(<FilesSettingsSection {...props} />);
    expect(await screen.findByText("The thumbnail cache couldn't be read")).toBeTruthy();
    answer("files_thumbnail_cache", { limit: 256 * 1024 * 1024, used: 0 });
    refuse("files_set_thumbnail_cache_limit", "");
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    const choice = await screen.findByRole("combobox", { name: "Choice" });
    fireEvent.change(choice, { target: { value: String(128 * 1024 * 1024) } });
    expect(
      await screen.findByText("The thumbnail limit couldn't be changed. Try again."),
    ).toBeTruthy();
  });
});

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

  it("chooses where backups go and backs up now", async () => {
    answer("files_backup_settings", { ...settings, folder: null });
    answer("files_set_backup_settings", (args: Record<string, unknown>) => args.settings);
    answer("files_back_up_now", "/Volumes/Backup/Misty/1.zip");
    picking.pickPaths.mockResolvedValueOnce(["/Volumes/Backup/Misty"]);
    show(<FilesBackupsSection {...props} />);
    expect(screen.getByText("Waiting: Back up to")).toBeTruthy();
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
    expect(await screen.findByRole("button", { name: "Choose folder" })).toBeTruthy();
    cleanup();
    answer("files_backup_settings", settings);
    refuse("files_back_up_now", "disk full");
    refuse("files_set_backup_settings", "read only");
    show(<FilesBackupsSection {...props} />);
    fireEvent.click(await screen.findByRole("button", { name: "Back up" }));
    expect(await screen.findByText("disk full")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("checkbox", { name: "Toggle" })[0]);
    expect(await screen.findByText("read only")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Restore" }));
    expect(screen.queryByText("Restore from this backup?")).toBeNull();
  });
});
