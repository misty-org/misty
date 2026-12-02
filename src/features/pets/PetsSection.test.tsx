import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SettingsContentProps } from "@/features/settings";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  const commands: Record<string, (args?: Record<string, unknown>) => unknown> = {};
  return {
    native: true,
    listeners,
    commands,
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
  };
});

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => host.native,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args?: Record<string, unknown>) => {
    const handler = host.commands[command];
    if (!handler) throw new Error(`unexpected ${command}`);
    return handler(args);
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, listener: (event: { payload: unknown }) => void) => {
    const set = host.listeners.get(name) ?? new Set();
    set.add(listener);
    host.listeners.set(name, set);
    return () => set.delete(listener);
  }),
}));
vi.mock("@/api/cache/api_cache", async (original) => ({
  ...(await original<object>()),
  readAPICache: async () => undefined,
  writeAPICache: async () => undefined,
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({ label, children }: { label: string; children: ReactNode }) => (
    <div role="group" aria-label={label}>
      {children}
    </div>
  ),
  DesktopSettingsRowSkeleton: ({ label }: { label: string }) => (
    <div role="status" aria-label={`Waiting for ${label}`} />
  ),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: ({
    label,
    value,
    options,
    disabled,
    onValueChange,
  }: {
    label?: string;
    value: string;
    options: { value: string; label: string }[];
    disabled?: boolean;
    onValueChange(value: string): void;
  }) => (
    <select
      aria-label={label}
      value={value}
      disabled={disabled}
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
      checked={checked}
      disabled={disabled}
      onChange={(event) => onChange(event.target.checked)}
    />
  ),
}));

import { invoke } from "@tauri-apps/api/core";
import { clearCachedResources } from "@/api/cache/cached_resource";
import { useConfirmRequest } from "@/shared/lib/confirm_action";
import { PetsSection } from "./PetsSection";
import type { PetSettings } from "./pets_api";

const invoked = vi.mocked(invoke);
const cat = { id: "cat", displayName: "Cat", description: "", spriteVersionNumber: 1 };
const dog = { id: "dog", displayName: "Dog", description: "", spriteVersionNumber: 1 };
let listing: { pets: (typeof cat)[]; settings: PetSettings };

function calls(command: string) {
  return invoked.mock.calls.filter(([name]) => name === command).map(([, args]) => args);
}

function settingsProps(more: Partial<SettingsContentProps> = {}): SettingsContentProps {
  return {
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
    ...more,
  };
}

const show = () =>
  render(
    <TooltipProvider>
      <PetsSection {...settingsProps()} />
      <NoticeViewport />
    </TooltipProvider>,
  );

const row = (name: string) => within(screen.getByRole("group", { name }));

beforeEach(() => {
  host.native = true;
  clearCachedResources();
  invoked.mockClear();
  host.listeners.clear();
  for (const key of Object.keys(host.commands)) delete host.commands[key];
  listing = {
    pets: [cat, dog],
    settings: { enabled: false, petId: "cat", scale: 1, position: null },
  };
  host.commands.pet_list = () => structuredClone(listing);
  host.commands.pet_set_visible = (args) => {
    listing.settings.enabled = Boolean(args?.visible);
  };
  host.commands.pet_select = (args) => {
    listing.settings.petId = String(args?.id);
  };
  host.commands.pet_set_scale = (args) => {
    listing.settings.scale = Number(args?.scale);
  };
  host.commands.pet_remove = (args) => {
    listing.pets = listing.pets.filter((pet) => pet.id !== args?.id);
    listing.settings.petId = "";
  };
});

afterEach(cleanup);

describe("the pets settings", () => {
  it("shows nothing outside the app", () => {
    host.native = false;
    const { container } = show();
    expect(container.querySelector("[role=group]")).toBeNull();
  });

  it("waits for the pets, then shows the chosen one", async () => {
    show();
    expect(screen.getByRole("status", { name: "Waiting for Pet" })).toBeTruthy();
    expect(await screen.findByRole("group", { name: "Show pet" })).toBeTruthy();
    expect((row("Pet").getByRole("combobox", { name: "Pet" }) as HTMLSelectElement).value).toBe(
      "cat",
    );
    expect((row("Size").getByRole("combobox") as HTMLSelectElement).value).toBe("1");
    expect(row("Show pet").getByRole("checkbox")).toHaveProperty("checked", false);
  });

  it("shows, picks and sizes the pet", async () => {
    show();
    const toggle = await screen.findByRole("checkbox");
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(row("Show pet").getByRole("checkbox")).toHaveProperty("checked", true),
    );
    expect(calls("pet_set_visible")).toEqual([{ visible: true }]);
    fireEvent.change(row("Pet").getByRole("combobox"), { target: { value: "dog" } });
    await waitFor(() =>
      expect((row("Pet").getByRole("combobox") as HTMLSelectElement).value).toBe("dog"),
    );
    expect(calls("pet_select")).toEqual([{ id: "dog" }]);
    fireEvent.change(row("Size").getByRole("combobox"), { target: { value: "1.5" } });
    await waitFor(() =>
      expect((row("Size").getByRole("combobox") as HTMLSelectElement).value).toBe("1.5"),
    );
    expect(calls("pet_set_scale")).toEqual([{ scale: 1.5 }]);
  });

  it("imports a pet and shows it when pets were hidden", async () => {
    host.commands.pet_import = () => {
      listing.pets.push({ ...cat, id: "fox", displayName: "Fox" });
      return { id: "fox" };
    };
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Import" }));
    await waitFor(() => expect(calls("pet_set_visible")).toEqual([{ visible: true }]));
    expect(await screen.findByRole("option", { name: "Fox" })).toBeTruthy();
    host.commands.pet_import = () => null;
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    await waitFor(() => expect(calls("pet_import")).toHaveLength(2));
    expect(calls("pet_set_visible")).toHaveLength(1);
  });

  it("removes the pet only once the person agrees", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
    await waitFor(() => expect(useConfirmRequest.getState().request).not.toBeNull());
    expect(useConfirmRequest.getState().request?.message).toContain("Cat");
    useConfirmRequest.getState().request?.answer(false);
    await Promise.resolve();
    expect(calls("pet_remove")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(useConfirmRequest.getState().request).not.toBeNull());
    useConfirmRequest.getState().request?.answer(true);
    await waitFor(() => expect(calls("pet_remove")).toEqual([{ id: "cat" }]));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Remove" })).toBeNull());
    expect(row("Show pet").getByRole("checkbox")).toHaveProperty("disabled", true);
  });

  it("says when a change fails, and reloads when the pet changes elsewhere", async () => {
    host.commands.pet_set_visible = () => {
      throw new Error("The pet window couldn't open");
    };
    show();
    fireEvent.click(await screen.findByRole("checkbox"));
    expect(await screen.findByText("The pet window couldn't open")).toBeTruthy();
    listing.settings.petId = "dog";
    await waitFor(() => expect(host.listeners.get("misty://pet-settings-changed")?.size).toBe(1));
    host.emit("misty://pet-settings-changed", {});
    await waitFor(() =>
      expect((row("Pet").getByRole("combobox") as HTMLSelectElement).value).toBe("dog"),
    );
  });

  it("says when the pets can't be read, and tries again", async () => {
    let fail = true;
    host.commands.pet_list = () => {
      if (fail) throw new Error("Pets folder is missing");
      return structuredClone(listing);
    };
    show();
    expect(await screen.findByText("Pets folder is missing")).toBeTruthy();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("group", { name: "Show pet" })).toBeTruthy();
  });

  it("offers only importing when there are no pets", async () => {
    listing = { pets: [], settings: { enabled: false, petId: "", scale: 2, position: null } };
    show();
    expect(await screen.findByRole("button", { name: "Import" })).toBeTruthy();
    expect(row("Pet").queryByRole("combobox")).toBeNull();
    expect(screen.queryByRole("button", { name: "Remove" })).toBeNull();
    expect(row("Size").getByRole("combobox")).toHaveProperty("disabled", true);
  });
});
