import { describe, expect, it, vi } from "vitest";
import {
  ACTION_CATALOG,
  PERMANENTLY_DISALLOWED_ACTIONS,
  WINDOW_ACTIONS,
  validateDomainsAgainstCatalog,
} from "./catalog.js";
import {
  WINDOW_ACTION_HANDLERS,
  createMistyDomains,
  createMistyToolRouter,
  type MistyToolContext,
} from "./domains.js";
import type { ToolResult } from "./toolTypes.js";

const textOf = ({ content: [first] }: ToolResult) =>
  first?.type === "text" ? first.text : undefined;

describe("actions_generated.json catalog parity", () => {
  it("passes strict catalog parity validation across every window domain and action", () => {
    const domains = createMistyDomains();
    expect(() => validateDomainsAgainstCatalog(domains)).not.toThrow();

    const hostedDomains = new Set(domains.map((d) => d.name));
    expect([...hostedDomains]).toEqual(["app", "build", "preview", "theme"]);

    // Every generated WindowAction has a typed handler and registered domain action.
    expect(Object.keys(WINDOW_ACTION_HANDLERS).sort()).toEqual([...WINDOW_ACTIONS].sort());
    expect([...ACTION_CATALOG.window_actions].sort()).toEqual([...WINDOW_ACTIONS].sort());

    const registeredFullNames: string[] = [];
    for (const spec of ACTION_CATALOG.actions) {
      if (!hostedDomains.has(spec.domain)) continue;
      const domain = domains.find((d) => d.name === spec.domain)!;
      const registered = domain.actions.find((a) => a.name === spec.action);
      if (spec.fixed_limit === "never") {
        expect(registered).toBeUndefined();
      } else {
        expect(registered).toBeDefined();
        registeredFullNames.push(`${spec.domain}.${spec.action}`);
        expect(registered?.safety).toBe(spec.safety);
        expect(registered?.inputSchema).toEqual(spec.input_schema);
        expect(registered?.inputSchema.additionalProperties).toBe(false);
        expect(
          Object.keys((registered?.inputSchema.properties ?? {}) as Record<string, unknown>).sort(),
        ).toEqual([...spec.allowed_fields].sort());
        expect([...((registered?.inputSchema.required ?? []) as string[])].sort()).toEqual(
          [...spec.required_fields].sort(),
        );
      }
    }
    expect(registeredFullNames.sort()).toEqual([...WINDOW_ACTIONS].sort());
  });

  it("removes and explicitly rejects every permanently disallowed action", async () => {
    const router = createMistyToolRouter();
    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Bot" } };
    const forbidden = [
      ["spaces", "delete"],
      ["spaces", "channel_delete"],
      ["spaces", "message_delete"],
      ["library", "delete"],
      ["library", "version_delete"],
      ["library", "set_visibility"],
      ["teams", "delete"],
      ["teams", "task_delete"],
      ["teams", "project_delete"],
      ["memory", "delete"],
      ["bots", "update_permissions"],
    ] as const;

    for (const [domain, action] of forbidden) {
      expect(PERMANENTLY_DISALLOWED_ACTIONS.has(`${domain}.${action}`)).toBe(true);
      expect(router.safetyOf(domain, action)).toBeUndefined();
      const res = await router.call(domain, { action, spaceId: "sp_1" }, ctx);
      expect(res.isError).toBe(true);
    }
  });

  it("rejects unknown input fields cleanly with isError: true across window domains and help", async () => {
    const router = createMistyToolRouter();
    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Bot" } };

    const unknownOnTool = await router.call(
      "app",
      { action: "notify", title: "Hi", bogus: "nope" },
      ctx,
    );
    expect(unknownOnTool.isError).toBe(true);
    expect(textOf(unknownOnTool)).toContain('unknown field "bogus"');

    const unknownOnHelp = await router.call("help", { domain: "app", bogus: 123 }, ctx);
    expect(unknownOnHelp.isError).toBe(true);
    expect(textOf(unknownOnHelp)).toContain('unknown field "bogus"');
  });

  it("enforces valid desktop pages on app.navigate and writable allowlist on app.settings_update", async () => {
    const router = createMistyToolRouter();
    const navigate = vi.fn(async (route: string) => ({ opened: route }));
    const updateSettings = vi.fn(async (patch: Record<string, unknown>) => ({
      updated: Object.keys(patch),
    }));
    const ctx: MistyToolContext = {
      spaceId: "sp_1",
      agent: { id: "ag_1", name: "Bot" },
      app: {
        openArtifact: () => ({}),
        openChannel: () => ({}),
        openTeam: () => ({}),
        listTabs: () => [],
        focusTab: () => ({}),
        closeTab: () => ({}),
        notify: () => ({}),
        uiState: () => ({}),
        navigate,
        updateSettings,
      },
    };

    const badPage = await router.call("app", { action: "navigate", page: "plugins" }, ctx);
    expect(badPage.isError).toBe(true);
    expect(navigate).not.toHaveBeenCalled();

    const goodPage = await router.call("app", { action: "navigate", page: "calendar" }, ctx);
    expect(goodPage.isError).toBeUndefined();
    expect(navigate).toHaveBeenCalledWith("/calendar", true);

    const badSetting = await router.call(
      "app",
      { action: "settings_update", key: "remote.allow_control", value: true },
      ctx,
    );
    expect(badSetting.isError).toBe(true);
    expect(updateSettings).not.toHaveBeenCalled();

    const goodSetting = await router.call(
      "app",
      { action: "settings_update", key: "app.zoom", value: 1.25 },
      ctx,
    );
    expect(goodSetting.isError).toBeUndefined();
    expect(updateSettings).toHaveBeenCalledWith({ "app.zoom": 1.25 });
  });
});
