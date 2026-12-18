import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: invokeMock,
}));

import {
  PLUGIN_PROTOCOL_VERSION,
  createPluginBridgeDispatcher,
  parseBridgeIncoming,
} from "./bridge_rpc";

describe("bridge_rpc", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockResolvedValue(undefined);
  });

  it("correlates request envelopes to plugin_frame_post response envelopes", async () => {
    const dispatch = createPluginBridgeDispatcher({
      frameId: "panel:demo",
      onRequest: async (req) => {
        if (req.method === "workspace.readContext") {
          return { ok: true, value: { name: "misty" } };
        }
        return { ok: false, code: "unknown_method", error: "nope" };
      },
    });

    await dispatch({
      orca: 1,
      kind: "req",
      id: 42,
      frameId: "panel:demo",
      installId: "demo",
      surface: "panel",
      method: "workspace.readContext",
      params: {},
    });

    expect(invokeMock).toHaveBeenCalledWith("plugin_frame_post", {
      frameId: "panel:demo",
      message: {
        orca: PLUGIN_PROTOCOL_VERSION,
        kind: "res",
        id: 42,
        result: { name: "misty" },
      },
    });
  });

  it("converts thrown errors to action_failed responses and forwards events without replying", async () => {
    const onEvent = vi.fn();
    const dispatch = createPluginBridgeDispatcher({
      frameId: "panel:demo",
      onRequest: () => {
        throw new Error("boom");
      },
      onEvent,
    });

    await dispatch({
      orca: 1,
      kind: "req",
      id: 9,
      frameId: "panel:demo",
      method: "storage.get",
      params: { key: "x" },
    });

    expect(invokeMock).toHaveBeenCalledWith("plugin_frame_post", {
      frameId: "panel:demo",
      message: {
        orca: PLUGIN_PROTOCOL_VERSION,
        kind: "res",
        id: 9,
        error: { code: "action_failed", message: "boom", retryable: false },
      },
    });

    invokeMock.mockClear();
    await dispatch({
      orca: 1,
      kind: "evt",
      frameId: "panel:demo",
      event: "ready",
      payload: {},
    });
    expect(onEvent).toHaveBeenCalledTimes(1);
    expect(invokeMock).not.toHaveBeenCalled();

    // Ignores payloads for other frames or malformed payloads
    await dispatch({ kind: "req", id: 1, frameId: "panel:other", method: "storage.get" });
    expect(invokeMock).not.toHaveBeenCalled();
    expect(parseBridgeIncoming(null)).toBeNull();
    expect(parseBridgeIncoming({ frameId: "panel:demo", kind: "req" })).toBeNull();
  });
});
