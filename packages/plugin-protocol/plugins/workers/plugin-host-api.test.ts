import { describe, expect, it } from "vitest";
import {
  PLUGIN_HOST_API,
  PLUGIN_HOST_API_MINOR,
  PLUGIN_HOST_METHOD_NAMES,
  PLUGIN_STABLE_HOST_METHOD_NAMES,
  getPluginHostMethodSpec,
  isPluginExternalUrl,
  pluginFrameMethodsFor,
  pluginHostMethodsFor,
} from "./plugin-host-api";
import {
  PLUGIN_ERROR_CODES,
  PLUGIN_PROTOCOL_VERSION,
  pluginCancel,
  pluginError,
  pluginEvent,
  pluginFailure,
  pluginRequest,
  pluginResult,
  readPluginEnvelope,
} from "../frames/plugin-protocol";

describe("Orca Plugin Host API 1.10 protocol port", () => {
  it("exposes all 42 host API methods at minor 10", () => {
    expect(PLUGIN_HOST_API_MINOR).toBe(10);
    expect(PLUGIN_HOST_METHOD_NAMES.length).toBe(42);
    expect(PLUGIN_STABLE_HOST_METHOD_NAMES.length).toBe(42);
    expect(getPluginHostMethodSpec("workspace.readContext")?.capability).toBe("workspace:read");
    expect(getPluginHostMethodSpec("terminal.sendText")?.surfaces).toEqual(["worker"]);
    expect(getPluginHostMethodSpec("shell.openExternal")?.userActivation).toBe(true);
    expect(getPluginHostMethodSpec("files.saveAs")?.userActivation).toBe(true);
    expect(getPluginHostMethodSpec("editor.readTypography")?.capability).toBeNull();
  });

  it("enforces frame vs worker surface visibility and isolated guest userActivation", () => {
    const workerMethods = pluginHostMethodsFor("worker");
    const iframePanelMethods = pluginFrameMethodsFor("panel", false);
    const isolatedPanelMethods = pluginFrameMethodsFor("panel", true);

    expect(workerMethods).toContain("terminal.sendText");
    expect(workerMethods).not.toContain("shell.openExternal");
    expect(workerMethods).not.toContain("files.saveAs");

    expect(iframePanelMethods).not.toContain("shell.openExternal");
    expect(iframePanelMethods).not.toContain("files.saveAs");
    expect(iframePanelMethods).not.toContain("terminal.sendText");

    expect(isolatedPanelMethods).toContain("shell.openExternal");
    expect(isolatedPanelMethods).toContain("files.saveAs");
    expect(isolatedPanelMethods).not.toContain("terminal.sendText");
  });

  it("validates external URL schemes and wire envelopes", () => {
    expect(isPluginExternalUrl("https://mistysys.com")).toBe(true);
    expect(isPluginExternalUrl("http://localhost:3000")).toBe(true);
    expect(isPluginExternalUrl("mailto:hi@mistysys.com")).toBe(true);
    expect(isPluginExternalUrl("file:///etc/passwd")).toBe(false);
    expect(isPluginExternalUrl("javascript:alert(1)")).toBe(false);

    expect(PLUGIN_ERROR_CODES).toContain("capability_denied");
    expect(PLUGIN_ERROR_CODES).toContain("timeout");

    expect(readPluginEnvelope(pluginRequest(1, "workspace.readContext"))).toEqual({
      orca: PLUGIN_PROTOCOL_VERSION,
      kind: "req",
      id: 1,
      method: "workspace.readContext",
      params: undefined,
    });
    expect(readPluginEnvelope(pluginResult(1, { ok: true }))?.kind).toBe("res");
    expect(
      readPluginEnvelope(pluginFailure(2, pluginError("timeout", "timed out")))?.kind,
    ).toBe("res");
    expect(readPluginEnvelope(pluginEvent("ready"))?.kind).toBe("evt");
    expect(readPluginEnvelope(pluginCancel(3))?.kind).toBe("cancel");
    expect(readPluginEnvelope({ orca: 2, kind: "req", id: 1, method: "x" })).toBeNull();
    expect(readPluginEnvelope({ orca: 1, kind: "req", id: "not-a-number", method: "x" })).toBeNull();
    expect(Object.keys(PLUGIN_HOST_API)).toHaveLength(42);
  });
});
