import "@/setup/feature_seams_desktop";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { dispatchShortcutEvent, invokeShortcutCommand, registerShortcutHandler } from "./Runtime";
import { detectShortcutPlatform } from "@/shared/shortcuts/bindings";

describe("shortcut dispatcher", () => {
  beforeEach(() => {
    useSettingsStore.setState({ shortcuts: null });
    useWorkspaceStore.persist.clearStorage();
    useWorkspaceStore.getState().reset();
  });

  it("runs a tool's shortcut only while that tool is focused", () => {
    useWorkspaceStore.getState().openSurface({
      surfaceId: "agents",
      groupKey: "tool:agents",
      title: "Agents",
      route: "/agents",
      instancePolicy: "single",
    });
    const spaceHandler = vi.fn();
    const remove = registerShortcutHandler("space.section_1", spaceHandler);
    const mac = detectShortcutPlatform() === "macos";
    const openSection = () =>
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", { key: "1", code: "Digit1", ctrlKey: !mac, metaKey: mac }),
      );
    openSection();
    expect(spaceHandler).not.toHaveBeenCalled();
    const space = useWorkspaceStore.getState().addSurface({
      surfaceId: "space",
      groupKey: "space:family:space",
      title: "Home",
      route: "/spaces/family/home",
    });
    useWorkspaceStore.getState().focusView(space.id);
    openSection();
    expect(spaceHandler).toHaveBeenCalledOnce();
    remove();
  });

  it("uses explicit handler priority and falls through when a handler declines", () => {
    const calls: string[] = [];
    const removeFallback = registerShortcutHandler("app.open_settings", () => {
      calls.push("fallback");
      return true;
    });
    const removeFocused = registerShortcutHandler(
      "app.open_settings",
      () => {
        calls.push("focused");
        return false;
      },
      () => true,
      100,
    );

    expect(
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", { key: ",", code: "Comma", metaKey: true }),
      ),
    ).toBe(true);
    expect(calls).toEqual(["focused", "fallback"]);
    removeFocused();
    removeFallback();
  });

  it("protects typing targets unless a command opts in", () => {
    useWorkspaceStore.getState().openSurface({
      surfaceId: "agents",
      groupKey: "tool:agents",
      title: "Files",
      route: "/agents",
      instancePolicy: "single",
    });
    const handler = vi.fn();
    const remove = registerShortcutHandler("explorer.copy", handler);
    const event = new KeyboardEvent("keydown", { key: "c", code: "KeyC", metaKey: true });
    Object.defineProperty(event, "target", { value: document.createElement("input") });
    expect(dispatchShortcutEvent(event)).toBe(false);
    expect(handler).not.toHaveBeenCalled();
    remove();
  });

  it("runs a global command typed in Agent chat", () => {
    const agentChat = document.createElement("main");
    agentChat.dataset.mistyAgentChat = "";
    const textarea = document.createElement("textarea");
    agentChat.appendChild(textarea);
    document.body.appendChild(agentChat);
    textarea.focus();
    const handler = vi.fn();
    const remove = registerShortcutHandler("app.open_settings", handler);
    const event = new KeyboardEvent("keydown", {
      key: ",",
      code: "Comma",
      metaKey: true,
    });
    Object.defineProperty(event, "target", { value: textarea });

    expect(dispatchShortcutEvent(event)).toBe(true);
    expect(invokeShortcutCommand("app.open_settings")).toBe(true);
    expect(handler).toHaveBeenCalledTimes(2);

    remove();
    agentChat.remove();
  });

  it("ignores repeat events for non-repeatable commands", () => {
    const handler = vi.fn();
    const remove = registerShortcutHandler("app.open_settings", handler);
    expect(
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", {
          key: ",",
          code: "Comma",
          metaKey: true,
          repeat: true,
        }),
      ),
    ).toBe(false);
    expect(handler).not.toHaveBeenCalled();
    remove();
  });

  it("dispatches Ctrl+Shift+Minus to app zoom out on Windows", () => {
    useSettingsStore.setState({
      shortcuts: {
        detectedPlatform: "windows",
        commandDefinitions: [],
        effectiveBindings: [],
        configPath: "",
        overrides: [],
      },
    });
    const handler = vi.fn();
    const remove = registerShortcutHandler("app.zoom_out", handler);

    expect(
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", {
          key: "_",
          code: "Minus",
          ctrlKey: true,
          shiftKey: true,
        }),
      ),
    ).toBe(true);
    expect(handler).toHaveBeenCalledOnce();
    remove();
  });

  it("dispatches Cmd+Minus, and Cmd+Shift+Minus, to app zoom out on macOS", () => {
    useSettingsStore.setState({
      shortcuts: {
        detectedPlatform: "macos",
        commandDefinitions: [],
        effectiveBindings: [],
        configPath: "",
        overrides: [],
      },
    });
    const handler = vi.fn();
    const remove = registerShortcutHandler("app.zoom_out", handler);

    expect(
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", { key: "-", code: "Minus", metaKey: true }),
      ),
    ).toBe(true);
    expect(handler).toHaveBeenCalledOnce();
    expect(
      dispatchShortcutEvent(
        new KeyboardEvent("keydown", {
          key: "_",
          code: "Minus",
          metaKey: true,
          shiftKey: true,
        }),
      ),
    ).toBe(true);
    expect(handler).toHaveBeenCalledTimes(2);
    remove();
  });

  it("switches Space sections with a number while a Space page is focused, tabs elsewhere", () => {
    const store = useWorkspaceStore.getState();
    store.openSurface({
      surfaceId: "space",
      groupKey: "space:alpha:tasks",
      title: "Projects",
      route: "/spaces/alpha/tasks",
      instancePolicy: "multiple",
    });
    const sectionHandler = vi.fn();
    const tabHandler = vi.fn();
    const removeSection = registerShortcutHandler("space.section_2", sectionHandler);
    const removeTab = registerShortcutHandler("workspace.tab_2", tabHandler);
    const two = () => new KeyboardEvent("keydown", { key: "2", code: "Digit2", metaKey: true });

    expect(dispatchShortcutEvent(two())).toBe(true);
    expect(sectionHandler).toHaveBeenCalledOnce();
    expect(tabHandler).not.toHaveBeenCalled();

    store.openSurface({
      surfaceId: "agents",
      groupKey: "tool:agents",
      title: "Agents",
      route: "/agents",
      instancePolicy: "multiple",
    });
    expect(dispatchShortcutEvent(two())).toBe(true);
    expect(tabHandler).toHaveBeenCalledOnce();

    removeSection();
    removeTab();
  });

  it("handles a shortcut forwarded from a page an agent has open", () => {
    const settingsHandler = vi.fn();
    const remove = registerShortcutHandler("app.open_settings", settingsHandler);

    const platform = detectShortcutPlatform();
    const event = new KeyboardEvent("keydown", {
      key: ",",
      code: "Comma",
      metaKey: platform === "macos",
      ctrlKey: platform !== "macos",
    });
    expect(dispatchShortcutEvent(event, false)).toBe(true);
    expect(settingsHandler).toHaveBeenCalledOnce();

    remove();
  });
});
