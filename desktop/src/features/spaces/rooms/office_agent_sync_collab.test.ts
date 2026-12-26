import { describe, expect, it, vi } from "vitest";
import * as Y from "yjs";
import { Awareness } from "y-protocols/awareness";
import {
  createMistyToolRouter,
  joinAsAgent,
  jsonResult,
  type EditorDomainName,
  type EditorHandler,
} from "@misty/runtime";
import {
  isOfficeMutatingAction,
  publishOfficeEditEvent,
  subscribeOfficeEditEvents,
  type OfficeEditEvent,
} from "./office_agent_sync";

const ROUTED_EDITOR_DOMAINS = ["docs", "slides", "notebook", "sheets"] as const;

describe("shared rooms: per-owner attribution, revoked handler errors & host folder grant boundary", () => {
  it("runs concurrent independent agent operations across docs, slides, notebook, and sheets with per-owner attribution", async () => {
    const router = createMistyToolRouter();
    const recordedCalls: Array<{
      domain: EditorDomainName;
      action: string;
      agentId: string;
      agentName: string;
      spaceId: string;
    }> = [];

    const makeEditor =
      (domain: EditorDomainName): EditorHandler =>
      async (action, input, ctx) => {
        await Promise.resolve();
        const agentId = ctx.agent?.id ?? "unknown";
        const agentName = ctx.agent?.name ?? "Unknown";
        recordedCalls.push({ domain, action, agentId, agentName, spaceId: ctx.spaceId });
        if (isOfficeMutatingAction(domain, action)) {
          publishOfficeEditEvent({
            spaceId: ctx.spaceId,
            domain,
            artifactId: String(input.artifactId ?? ""),
            action,
            runId: `run-${agentId}-${domain}`,
            timestamp: Date.now(),
          });
        }
        return jsonResult({ ok: true, domain, action, agentId, agentName });
      };

    const editors: Record<EditorDomainName, EditorHandler> = {
      docs: makeEditor("docs"),
      slides: makeEditor("slides"),
      notebook: makeEditor("notebook"),
      whiteboard: makeEditor("whiteboard"),
      sheets: makeEditor("sheets"),
    };

    const events: OfficeEditEvent[] = [];
    const unsub = subscribeOfficeEditEvents({ spaceId: "space-release" }, (ev) => events.push(ev));

    try {
      const alexCtx = {
        spaceId: "space-release",
        agent: { id: "agent-alex", name: "Alex Agent" },
        editors,
      };
      const samCtx = {
        spaceId: "space-release",
        agent: { id: "agent-sam", name: "Sam Agent" },
        editors,
      };

      const results = await Promise.all([
        router.call(
          "docs",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-doc-1",
            baseVersion: 1,
            ops: [{ op: "insert", text: "Alex intro" }],
          },
          alexCtx,
        ),
        router.call(
          "docs",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-doc-1",
            baseVersion: 1,
            ops: [{ op: "insert", text: "Sam rollout" }],
          },
          samCtx,
        ),
        router.call(
          "slides",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-deck-1",
            baseVersion: 1,
            ops: [{ op: "slide_add" }],
          },
          alexCtx,
        ),
        router.call(
          "slides",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-deck-1",
            baseVersion: 1,
            ops: [{ op: "shape_add", slide: 0, text: "Sam Shape" }],
          },
          samCtx,
        ),
        router.call(
          "notebook",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-notebook-1",
            ops: [{ op: "write", markdown: "# Alex" }],
          },
          alexCtx,
        ),
        router.call(
          "notebook",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-notebook-1",
            ops: [{ op: "board_add", shapes: [{ type: "card" }] }],
          },
          samCtx,
        ),
        router.call(
          "sheets",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-sheet-1",
            baseVersion: 1,
            ops: [{ op: "set_cells", cells: { A1: "Alex" } }],
          },
          alexCtx,
        ),
        router.call(
          "sheets",
          {
            action: "edit",
            spaceId: "space-release",
            artifactId: "art-sheet-1",
            baseVersion: 1,
            ops: [{ op: "set_cells", cells: { B1: "Sam" } }],
          },
          samCtx,
        ),
      ]);

      expect(results.every((r) => !r.isError)).toBe(true);
      expect(recordedCalls).toHaveLength(8);

      for (const domain of ROUTED_EDITOR_DOMAINS) {
        const domainCalls = recordedCalls.filter((c) => c.domain === domain);
        expect(domainCalls.map((c) => c.agentId).sort()).toEqual(["agent-alex", "agent-sam"]);
      }

      expect(events).toHaveLength(8);
      expect(events.filter((e) => e.runId.startsWith("run-agent-alex-"))).toHaveLength(4);
      expect(events.filter((e) => e.runId.startsWith("run-agent-sam-"))).toHaveLength(4);
    } finally {
      unsub();
    }

    const doc = new Y.Doc();
    const awareness = new Awareness(doc);
    const host = { doc, awareness };
    const alexRoom = joinAsAgent(
      host,
      { id: "agent-alex", name: "Alex Agent" },
      { scope: (d) => d.getMap("shared") },
    );
    const samRoom = joinAsAgent(
      host,
      { id: "agent-sam", name: "Sam Agent" },
      { scope: (d) => d.getMap("shared") },
    );
    try {
      expect(alexRoom.clientId).not.toBe(samRoom.clientId);
      alexRoom.transact((d) => d.getMap("shared").set("k1", "from-alex"));
      samRoom.transact((d) => d.getMap("shared").set("k2", "from-sam"));
      expect(doc.getMap("shared").get("k1")).toBe("from-alex");
      expect(doc.getMap("shared").get("k2")).toBe("from-sam");

      const states = [...awareness.getStates().values()] as Array<{
        agent?: string;
        agent_identity?: { id: string; name: string };
      }>;
      expect(
        states.some((s) => s.agent === "agent-alex" && s.agent_identity?.name === "Alex Agent"),
      ).toBe(true);
      expect(
        states.some((s) => s.agent === "agent-sam" && s.agent_identity?.name === "Sam Agent"),
      ).toBe(true);
    } finally {
      alexRoom.destroy();
      samRoom.destroy();
      awareness.destroy();
      doc.destroy();
    }
  });

  it("returns an explicit error when a revoked or disconnected editor handler or room handle is invoked", async () => {
    const router = createMistyToolRouter();
    const sampleInputs: Record<(typeof ROUTED_EDITOR_DOMAINS)[number], Record<string, unknown>> = {
      docs: {
        action: "edit",
        spaceId: "space-release",
        artifactId: "art-1",
        ops: [{ op: "insert", text: "blocked" }],
      },
      slides: {
        action: "edit",
        spaceId: "space-release",
        artifactId: "art-2",
        ops: [{ op: "slide_add" }],
      },
      notebook: {
        action: "edit",
        spaceId: "space-release",
        artifactId: "art-3",
        ops: [{ op: "write" }],
      },
      sheets: {
        action: "edit",
        spaceId: "space-release",
        artifactId: "art-4",
        ops: [{ op: "set_cells", cells: { A1: "blocked" } }],
      },
    };

    for (const domain of ROUTED_EDITOR_DOMAINS) {
      const result = await router.call(domain, sampleInputs[domain], {
        spaceId: "space-release",
        agent: { id: "agent-alex", name: "Alex Agent" },
        editors: {},
      });
      expect(result.isError).toBe(true);
      const message = result.content.map((c) => ("text" in c ? c.text : "")).join(" ");
      expect(message).toContain(
        `The ${domain} live editor handler is not connected in this session.`,
      );
    }

    const doc = new Y.Doc();
    const awareness = new Awareness(doc);
    const agent = joinAsAgent({ doc, awareness }, { id: "agent-revoked", name: "Revoked Agent" });
    agent.destroy();
    expect(() => agent.transact((d) => d.getText("content").insert(0, "nope"))).toThrow(
      "Revoked Agent has left this room.",
    );
    awareness.destroy();
    doc.destroy();
  });

  it("prevents app and editor operations from expanding host folder grants", async () => {
    const router = createMistyToolRouter();
    const grantExpansionActions = [
      "grant_folder",
      "expand_grants",
      "add_workspace_grant",
      "read_host_file",
      "write_host_file",
    ];

    const guardedDomains = new Set<string>([...ROUTED_EDITOR_DOMAINS, "app"]);
    for (const def of router.tools()) {
      if (!guardedDomains.has(def.name)) continue;
      const schemaStr = JSON.stringify(def.inputSchema);
      for (const forbidden of grantExpansionActions) {
        expect(schemaStr).not.toContain(forbidden);
      }
    }

    const spyEditor = vi.fn(async () => jsonResult({ ok: true }));
    const ctx = {
      spaceId: "space-release",
      agent: { id: "agent-plugin", name: "Plugin Agent" },
      editors: {
        docs: spyEditor,
        slides: spyEditor,
        notebook: spyEditor,
        whiteboard: spyEditor,
        sheets: spyEditor,
      },
    };
    for (const domain of [...ROUTED_EDITOR_DOMAINS, "app"] as const) {
      for (const action of grantExpansionActions) {
        const res = await router.call(domain, { action, path: "/etc/passwd" }, ctx);
        expect(res.isError).toBe(true);
      }
    }
    expect(spyEditor).not.toHaveBeenCalled();
  });
});
