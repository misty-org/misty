import { describe, expect, it, vi } from "vitest";
import { createDirectSpaceClients } from "../api_client.js";
import { createMistyToolRouter, type MistyToolContext } from "./domains.js";
import { paginate, textResult } from "./router.js";

describe("Misty domain router", () => {
  it("exposes catalog-backed top-level tools and supports progressive help discovery", async () => {
    const router = createMistyToolRouter();
    const names = router.tools().map((t) => t.name);
    expect(names).toEqual([
      "help",
      "docs",
      "sheets",
      "slides",
      "canvas",
      "spaces",
      "library",
      "projects",
      "memory",
      "calendar",
      "pages",
      "bots",
      "automations",
      "app",
      "preview",
      "theme",
      "editor",
    ]);

    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Claude" } };
    const overview = await router.call("help", {}, ctx);
    expect(overview.isError).toBeUndefined();
    expect(overview.content[0]?.text).toContain('"name": "docs"');
    expect(overview.content[0]?.text).toContain('"name": "calendar"');
    expect(overview.content[0]?.text).toContain('"name": "pages"');
    expect(overview.content[0]?.text).toContain('"name": "automations"');
    expect(overview.content[0]?.text).toContain('"name": "bots"');

    const docsActions = await router.call("help", { domain: "docs" }, ctx);
    expect(docsActions.content[0]?.text).toContain('"name": "edit"');
    expect(docsActions.content[0]?.text).toContain('"safety":');

    const editSchema = await router.call("help", { domain: "docs", action: "edit" }, ctx);
    expect(editSchema.content[0]?.text).toContain('"ops"');
  });

  it("filters to read-only actions when readOnlyOnly is enabled (Plan mode)", () => {
    const router = createMistyToolRouter();
    const readOnlyTools = router.tools({ readOnlyOnly: true });
    const spacesTool = readOnlyTools.find((t) => t.name === "spaces");
    expect(spacesTool).toBeDefined();
    const actionEnum =
      (spacesTool?.inputSchema.properties as Record<string, { enum?: string[] }>)?.action?.enum ?? [];
    expect(actionEnum).toContain("info");
    expect(actionEnum).toContain("messages_read");
    expect(actionEnum).toContain("thread_read");
    expect(actionEnum).not.toContain("message_send");
    expect(spacesTool?.annotations?.readOnlyHint).toBe(true);
  });

  it("reports per-action safety tiers matching actions_generated.json", () => {
    const router = createMistyToolRouter();
    expect(router.safetyOf("spaces", "info")).toBe("read");
    expect(router.safetyOf("spaces", "message_edit")).toBe("admin");
    expect(router.safetyOf("docs", "edit")).toBe("write");
    expect(router.safetyOf("memory", "request_public")).toBe("admin");
    expect(router.safetyOf("pages", "add_to_library")).toBe("admin");
    expect(router.safetyOf("theme", "get")).toBe("read");
    expect(router.safetyOf("preview", "list")).toBe("read");
    expect(router.safetyOf("editor", "open")).toBe("write");
  });

  it("offers native domain actions with readOnlyOnly filtering and host dispatch", async () => {
    const router = createMistyToolRouter();
    const nativeNames = ["preview", "theme", "editor"];
    const nativeActionCount = router.domains
      .filter((d) => nativeNames.includes(d.name))
      .reduce((sum, d) => sum + d.actions.length, 0);
    expect(nativeActionCount).toBe(5);

    const readOnlyTools = router.tools({ readOnlyOnly: true });
    const previewReadOnly = readOnlyTools.find((t) => t.name === "preview");
    const previewActions =
      (previewReadOnly?.inputSchema.properties as Record<string, { enum?: string[] }>)?.action?.enum ?? [];
    expect(previewActions).toEqual(["list"]);

    const handler = vi.fn(async () => textResult("dark"));
    const res = await router.call("theme", { action: "get" }, {
      spaceId: "sp_1",
      agent: null,
      native: { theme: handler },
    });
    expect(res.content[0]?.text).toBe("dark");
    expect(handler).toHaveBeenCalledOnce();
  });

  it("self-corrects when required parameters are missing, have wrong types, or include unknown fields", async () => {
    const router = createMistyToolRouter();
    const ctx: MistyToolContext = { spaceId: "sp_1", agent: { id: "ag_1", name: "Codex" } };

    const missing = await router.call("docs", { action: "find", spaceId: "sp_1", artifactId: "art_1" }, ctx);
    expect(missing.isError).toBe(true);
    expect(missing.content[0]?.text).toContain("missing required field");
    expect(missing.content[0]?.text).toContain("query");

    const badType = await router.call(
      "docs",
      { action: "render", spaceId: "sp_1", artifactId: "art_1", page: "not-a-number" },
      ctx,
    );
    expect(badType.isError).toBe(true);
    expect(badType.content[0]?.text).toContain("expected number");

    const extraField = await router.call(
      "docs",
      { action: "read", spaceId: "sp_1", artifactId: "art_1", extra: true },
      ctx,
    );
    expect(extraField.isError).toBe(true);
    expect(extraField.content[0]?.text).toContain('unknown field "extra"');
  });

  it("saves content to the Space Library via library.save using presigned uploads", async () => {
    const router = createMistyToolRouter();
    const fetch = vi.fn<typeof globalThis.fetch>(async (url, init) => {
      const target = String(url);
      if (target.endsWith("/artifacts/uploads")) {
        return Response.json({ upload_id: "up_9", present: true });
      }
      if (target.endsWith("/artifacts") && init?.method === "POST") {
        const body = JSON.parse(String(init.body)) as { name: string };
        return Response.json({
          id: "art_new",
          space_id: "sp_1",
          name: body.name,
          mime: "text/plain",
          size: 16,
          version_count: 1,
        });
      }
      return Response.json({});
    });
    const clients = createDirectSpaceClients({ server: "https://misty.invalid", spaceId: "sp_1", fetch });
    const res = await router.call(
      "library",
      { action: "save", spaceId: "sp_1", name: "summary.txt", content: "generated output", mime: "text/plain" },
      { spaceId: "sp_1", agent: { id: "ag_1", name: "Bot" }, clients },
    );
    expect(res.isError).toBeUndefined();
    expect(res.content[0]?.text).toContain('"id": "art_new"');
  });

  it("routes editor actions to connected handlers with agent identity", async () => {
    const router = createMistyToolRouter();
    const docsHandler = vi.fn(() => textResult("Updated Spec.docx"));
    const ctx: MistyToolContext = {
      spaceId: "sp_1",
      agent: { id: "ag_1", name: "EditorAgent" },
      editors: { docs: docsHandler },
    };
    const res = await router.call(
      "docs",
      { action: "edit", spaceId: "sp_1", artifactId: "art_1", ops: [{ type: "insert", text: "Hello" }] },
      ctx,
    );
    expect(res.isError).toBeUndefined();
    expect(docsHandler).toHaveBeenCalledWith(
      "edit",
      { action: "edit", spaceId: "sp_1", artifactId: "art_1", ops: [{ type: "insert", text: "Hello" }] },
      ctx,
    );
  });

  it("paginates large arrays cleanly with truncation metadata", () => {
    const items = Array.from({ length: 120 }, (_, i) => i);
    const page1 = paginate(items, { limit: 50, offset: 0 });
    expect(page1.items.length).toBe(50);
    expect(page1.total).toBe(120);
    expect(page1.truncated).toBe(true);
    expect(page1.nextOffset).toBe(50);

    const page3 = paginate(items, { limit: 50, offset: 100 });
    expect(page3.items.length).toBe(20);
    expect(page3.truncated).toBe(false);
    expect(page3.nextOffset).toBeUndefined();
  });
});
