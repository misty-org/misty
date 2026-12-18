import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  tauri: false,
}));

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: env.invoke,
}));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => env.tauri,
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, handler: (event: { payload: unknown }) => void) => {
    env.listeners.set(eventName, handler);
    return () => {
      env.listeners.delete(eventName);
    };
  }),
}));

import { PluginPanelHost } from "./PluginPanelHost";
import type { PluginPanelEntry } from "./plugin_surfaces";

const COMPONENTS_PANEL: PluginPanelEntry = {
  panelKey: "file.demo:summary",
  pluginKey: "file.demo",
  pluginName: "Demo Plugin",
  id: "summary",
  title: "Demo Summary",
  ui: "components",
  entry: "dist/panel.mjs",
  whenHidden: "close",
  assets: {
    "dist/panel.mjs":
      "import { Button, h } from 'orca'; export default () => h(Button, {}, 'Run');",
  },
};

describe("PluginPanelHost declarative guest runtime", () => {
  beforeEach(() => {
    env.invoke.mockReset();
    env.invoke.mockResolvedValue("misty-plugin-frame-1");
    env.listeners.clear();
    env.tauri = false;
  });

  afterEach(() => {
    cleanup();
  });

  it("mounts a hidden iframe fallback when not in Tauri desktop", () => {
    render(<PluginPanelHost panel={COMPONENTS_PANEL} />);
    const iframe = document.querySelector("iframe");
    expect(iframe).toBeTruthy();
    expect(iframe?.getAttribute("srcdoc")).toContain("importmap");
  });

  it("opens a hidden declarative Tauri child webview, hydrates on ui.ready, renders ui.render, and dispatches ui.event", async () => {
    env.tauri = true;
    const onGuestEvent = vi.fn();
    render(<PluginPanelHost panel={COMPONENTS_PANEL} onGuestEvent={onGuestEvent} />);

    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith(
        "plugin_frame_open",
        expect.objectContaining({
          frameId: "panel:file.demo:summary",
          installId: "file.demo",
          entry: "dist/panel.mjs",
          visible: false,
          surface: "panel",
          declarative: true,
          documentId: "doc:file.demo:summary",
        }),
      ),
    );

    await waitFor(() => expect(env.listeners.has("misty://plugin-bridge")).toBe(true));
    const bridgeHandler = env.listeners.get("misty://plugin-bridge")!;

    act(() => {
      bridgeHandler({
        payload: {
          orca: 1,
          kind: "evt",
          frameId: "panel:file.demo:summary",
          event: "ui.ready",
          payload: { document: "doc:file.demo:summary" },
        },
      });
    });

    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith(
        "plugin_frame_post",
        expect.objectContaining({
          frameId: "panel:file.demo:summary",
          message: expect.objectContaining({
            orca: 1,
            kind: "evt",
            event: "ui.hydrate",
          }),
        }),
      ),
    );

    act(() => {
      bridgeHandler({
        payload: {
          orca: 1,
          kind: "evt",
          frameId: "panel:file.demo:summary",
          event: "ui.render",
          payload: {
            document: "doc:file.demo:summary",
            revision: 1,
            tree: {
              type: "Button",
              props: { onPress: { $callback: "cb_1" } },
              children: ["Trigger Action"],
            },
          },
        },
      });
    });

    const btn = await screen.findByRole("button", { name: "Trigger Action" });
    fireEvent.click(btn);

    expect(onGuestEvent).toHaveBeenCalledWith("cb_1", []);
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith(
        "plugin_frame_post",
        expect.objectContaining({
          frameId: "panel:file.demo:summary",
          message: expect.objectContaining({
            orca: 1,
            kind: "evt",
            event: "ui.event",
            payload: expect.objectContaining({
              document: "doc:file.demo:summary",
              callback: "cb_1",
            }),
          }),
        }),
      ),
    );
  });
});
