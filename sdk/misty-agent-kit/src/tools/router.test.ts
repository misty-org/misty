import { describe, expect, it, vi } from "vitest";
import { createMistyToolRouter, type MistyToolContext } from "./domains.js";
import { jsonResult, textResult } from "./router.js";
import type { ToolResult } from "./toolTypes.js";

const textOf = ({ content: [first] }: ToolResult) =>
  first?.type === "text" ? first.text : undefined;

describe("Misty window domain router", () => {
  it("exposes only window-hosted domains and supports progressive help discovery", async () => {
    const router = createMistyToolRouter();
    const names = router.tools().map((t) => t.name);
    expect(names).toEqual(["help", "app", "build", "preview", "theme"]);

    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Claude" } };
    const overview = await router.call("help", {}, ctx);
    expect(overview.isError).toBeUndefined();
    expect(textOf(overview)).toContain('"name": "app"');
    expect(textOf(overview)).toContain('"name": "preview"');
    expect(textOf(overview)).toContain('"name": "theme"');
    expect(textOf(overview)).not.toContain('"name": "spaces"');
    expect(textOf(overview)).not.toContain('"name": "docs"');

    const appActions = await router.call("help", { domain: "app" }, ctx);
    expect(textOf(appActions)).toContain('"name": "navigate"');
    expect(textOf(appActions)).toContain('"safety":');

    const navSchema = await router.call("help", { domain: "app", action: "navigate" }, ctx);
    expect(textOf(navSchema)).toContain('"page"');
  });

  it("filters to read-only actions when readOnlyOnly is enabled (Plan mode)", () => {
    const router = createMistyToolRouter();
    const readOnlyTools = router.tools({ readOnlyOnly: true });
    const appTool = readOnlyTools.find((t) => t.name === "app");
    expect(appTool).toBeDefined();
    const actionEnum =
      (appTool?.inputSchema.properties as Record<string, { enum?: string[] }>)?.action?.enum ?? [];
    expect(actionEnum).toEqual(["ui_state", "settings_get"]);
    expect(appTool?.annotations?.readOnlyHint).toBe(true);
  });

  it("reports per-action safety tiers matching actions_generated.json", () => {
    const router = createMistyToolRouter();
    expect(router.safetyOf("app", "ui_state")).toBe("read");
    expect(router.safetyOf("app", "navigate")).toBe("write");
    expect(router.safetyOf("app", "settings_get")).toBe("read");
    expect(router.safetyOf("app", "settings_update")).toBe("write");
    expect(router.safetyOf("theme", "get")).toBe("read");
    expect(router.safetyOf("theme", "set")).toBe("write");
    expect(router.safetyOf("preview", "list")).toBe("read");
    expect(router.safetyOf("preview", "open")).toBe("write");
  });

  it("offers native domain actions with readOnlyOnly filtering and host dispatch", async () => {
    const router = createMistyToolRouter();
    const nativeNames = ["preview", "theme"];
    const nativeActionCount = router.domains
      .filter((d) => nativeNames.includes(d.name))
      .reduce((sum, d) => sum + d.actions.length, 0);
    expect(nativeActionCount).toBe(4);

    const readOnlyTools = router.tools({ readOnlyOnly: true });
    const previewReadOnly = readOnlyTools.find((t) => t.name === "preview");
    const previewActions =
      (previewReadOnly?.inputSchema.properties as Record<string, { enum?: string[] }>)?.action
        ?.enum ?? [];
    expect(previewActions).toEqual(["list"]);

    const handler = vi.fn(async () => textResult("dark"));
    const res = await router.call(
      "theme",
      { action: "get" },
      {
        spaceId: "sp_1",
        agent: null,
        native: { theme: handler },
      },
    );
    expect(textOf(res)).toBe("dark");
    expect(handler).toHaveBeenCalledOnce();
  });

  it("self-corrects when required parameters are missing, have wrong types, or include unknown fields", async () => {
    const router = createMistyToolRouter();
    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Codex" } };

    const missing = await router.call("app", { action: "navigate" }, ctx);
    expect(missing.isError).toBe(true);
    expect(textOf(missing)).toContain("missing required field");
    expect(textOf(missing)).toContain("page");

    const badType = await router.call(
      "app",
      { action: "navigate", page: "work", newTab: "yes" },
      ctx,
    );
    expect(badType.isError).toBe(true);
    expect(textOf(badType)).toContain("expected boolean");

    const extraField = await router.call("theme", { action: "get", extra: true }, ctx);
    expect(extraField.isError).toBe(true);
    expect(textOf(extraField)).toContain('unknown field "extra"');
  });

  it("prevents window app operations from expanding host folder grants", async () => {
    const router = createMistyToolRouter();
    const grantExpansionActions = [
      "grant_folder",
      "expand_grants",
      "add_workspace_grant",
      "read_host_file",
      "write_host_file",
    ];

    for (const def of router.tools()) {
      const schemaStr = JSON.stringify(def.inputSchema);
      for (const forbidden of grantExpansionActions) {
        expect(schemaStr).not.toContain(forbidden);
      }
    }

    const spy = vi.fn(async () => jsonResult({ ok: true }));
    const ctx = {
      spaceId: "space-release",
      agent: { id: "agent-plugin", name: "Plugin Agent" },
      native: { theme: spy, preview: spy },
    };
    for (const domain of ["app", "theme", "preview"] as const) {
      for (const action of grantExpansionActions) {
        const res = await router.call(domain, { action, path: "/etc/passwd" }, ctx);
        expect(res.isError).toBe(true);
      }
    }
    expect(spy).not.toHaveBeenCalled();
  });
});
