import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider, resetNotices } from "@misty/ui";

const native = vi.hoisted(() => ({
  calls: [] as Array<[string, Record<string, unknown>]>,
  channels: [] as unknown[],
  fail: {} as Record<string, string>,
  models: { models: [] as string[], endpoint: "" },
  cc: { installed: false, changed: false, providers: 0, hash: "h", modifiedMs: 0 },
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    native.calls.push([command, args]);
    if (native.fail[command]) throw new Error(native.fail[command]);
    switch (command) {
      case "engine_channels_list":
        return native.channels;
      case "engine_cc_switch_check":
        return native.cc;
      case "engine_cc_switch_import":
        return { added: 2, updated: 1, skipped: 0, removed: 0 };
      case "engine_channels_models":
        return native.models;
      case "engine_settings_get":
        return {};
      default:
        return undefined;
    }
  }),
}));

import { ChannelsSection } from "./ChannelsSection";
import { PSEUDO_LOCAL } from "./providers";
import { clearCachedResources } from "@/api/cache/cached_resource";

const relay = {
  id: "relay",
  hasKey: true,
  config: {
    name: "Team relay",
    remark: "Shared",
    baseUrl: "https://relay.example.test",
    model: "claude-opus",
  },
};

function claude(extra: Record<string, unknown> = {}) {
  return { engine: "claude", channels: [relay], current: null, enabled: true, ...extra };
}

const sent = (command: string) => native.calls.filter(([name]) => name === command);

function show() {
  return render(
    <TooltipProvider>
      <ChannelsSection />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  clearCachedResources();
  resetNotices();
  native.calls.length = 0;
  native.fail = {};
  native.channels = [claude()];
  native.models = { models: [], endpoint: "" };
  native.cc = { installed: false, changed: false, providers: 0, hash: "h", modifiedMs: 0 };
});

afterEach(cleanup);

describe("an engine's channels", () => {
  it("lists the engine's channels with what each one runs on", async () => {
    show();
    expect(await screen.findByText("Team relay")).toBeTruthy();
    expect(screen.getByText("Shared, claude-opus on relay.example.test")).toBeTruthy();
    expect(screen.getByLabelText("Key saved")).toBeTruthy();
    const own = screen.getByRole("switch", { name: "Claude Code's own config" });
    expect(own.getAttribute("aria-checked")).toBe("true");
  });

  it("switches the engine onto a channel, then back to its own config", async () => {
    show();
    const relaySwitch = await screen.findByRole("switch", { name: "Team relay" });
    native.channels = [claude({ current: "relay" })];
    fireEvent.click(relaySwitch);
    await waitFor(() =>
      expect(sent("engine_channels_set_current")[0]?.[1]).toEqual({
        engine: "claude",
        id: "relay",
      }),
    );
    await waitFor(() =>
      expect(
        screen
          .getByRole("switch", { name: "Claude Code's own config" })
          .getAttribute("aria-checked"),
      ).toBe("false"),
    );
    fireEvent.click(screen.getByRole("switch", { name: "Claude Code's own config" }));
    await waitFor(() =>
      expect(sent("engine_channels_set_current")[1]?.[1]).toEqual({
        engine: "claude",
        id: PSEUDO_LOCAL,
      }),
    );
  });

  it("turns the engine off, hiding its channels", async () => {
    show();
    await screen.findByText("Team relay");
    native.channels = [claude({ enabled: false, current: "__disabled__" })];
    fireEvent.click(screen.getByRole("switch", { name: "Use Claude Code" }));
    await waitFor(() => expect(screen.queryByText("Team relay")).toBeNull());
    expect(sent("engine_channels_set_enabled")[0]?.[1]).toEqual({
      engine: "claude",
      enabled: false,
    });
  });

  it("shows why a change failed", async () => {
    native.fail.engine_channels_set_current = "The relay refused the key";
    show();
    fireEvent.click(await screen.findByRole("switch", { name: "Team relay" }));
    expect(await screen.findByText("The relay refused the key")).toBeTruthy();
  });

  it("says when the channels couldn't be read", async () => {
    native.fail.engine_channels_list = "No config folder";
    show();
    expect(await screen.findByText("No config folder")).toBeTruthy();
  });

  it("offers to import what changed in CC Switch, and says what came in", async () => {
    native.cc = { installed: true, changed: true, providers: 3, hash: "h", modifiedMs: 1 };
    show();
    expect(await screen.findByText("CC Switch changed: 3 channels to import")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Import" }));
    expect(await screen.findByText("Imported: 2 added, 1 updated, 0 removed")).toBeTruthy();
    expect(sent("engine_cc_switch_import")[0]?.[1]).toEqual({ engine: "all" });
    expect(screen.queryByText("CC Switch changed: 3 channels to import")).toBeNull();
  });
});

describe("editing a channel", () => {
  async function openEdit() {
    show();
    await screen.findByText("Team relay");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Actions for Team relay" }), {
      button: 0,
      pointerType: "mouse",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Edit" }));
    return screen.findByRole("dialog");
  }

  it("saves the edited name and URL, keeping the saved key out of the form", async () => {
    const dialog = within(await openEdit());
    expect(dialog.getByText("Edit channel")).toBeTruthy();
    const name = dialog.getByPlaceholderText("My relay") as HTMLInputElement;
    expect(name.value).toBe("Team relay");
    expect((dialog.getByPlaceholderText("Saved in the keychain") as HTMLInputElement).value).toBe(
      "",
    );
    fireEvent.change(name, { target: { value: "Night relay" } });
    fireEvent.click(dialog.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(sent("engine_channels_upsert")).toHaveLength(1));
    const [, args] = sent("engine_channels_upsert")[0]!;
    expect(args).toMatchObject({ engine: "claude", id: "relay" });
    expect(args.json).toMatchObject({
      name: "Night relay",
      remark: "Shared",
      baseUrl: "https://relay.example.test",
    });
    expect(args.json).not.toHaveProperty("apiKey");
  });

  it("won't save without an API URL and says it's needed", async () => {
    const dialog = within(await openEdit());
    fireEvent.change(dialog.getByPlaceholderText("https://…"), { target: { value: "" } });
    fireEvent.submit(dialog.getByRole("button", { name: "Save" }).closest("form")!);
    expect(await dialog.findByText("Enter the API URL")).toBeTruthy();
    expect(sent("engine_channels_upsert")).toHaveLength(0);
  });

  it("fetches the models the relay offers", async () => {
    native.models = { models: ["relay-large", "relay-small"], endpoint: "/v1/models" };
    const dialog = within(await openEdit());
    fireEvent.click(dialog.getByRole("button", { name: /Fetch models|Get models|Load models/ }));
    await waitFor(() => expect(sent("engine_channels_models")).toHaveLength(1));
    expect(sent("engine_channels_models")[0]![1]).toMatchObject({
      engine: "claude",
      id: "relay",
      baseUrl: "https://relay.example.test",
    });
  });

  it("flags JSON config that doesn't parse and won't save it", async () => {
    const dialog = within(await openEdit());
    fireEvent.change(dialog.getByRole("textbox", { name: "JSON config" }), {
      target: { value: "{ nope" },
    });
    expect(await dialog.findByText("Invalid JSON")).toBeTruthy();
    expect((dialog.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("deletes a channel only after asking", async () => {
    show();
    await screen.findByText("Team relay");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Actions for Team relay" }), {
      button: 0,
      pointerType: "mouse",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "Delete" }));
    const ask = await screen.findByRole("alertdialog");
    expect(within(ask).getByText("Delete “Team relay”?")).toBeTruthy();
    expect(sent("engine_channels_delete")).toHaveLength(0);
    fireEvent.click(within(ask).getByRole("button", { name: "Delete" }));
    await waitFor(() =>
      expect(sent("engine_channels_delete")[0]?.[1]).toEqual({ engine: "claude", id: "relay" }),
    );
  });
});
