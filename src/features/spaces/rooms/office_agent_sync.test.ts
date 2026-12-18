import { describe, expect, it, vi } from "vitest";
import {
  isOfficeAgentDomain,
  isOfficeMutatingAction,
  publishOfficeEditEvent,
  subscribeOfficeEditEvents,
} from "./office_agent_sync";

describe("office_agent_sync", () => {
  it("classifies read vs mutating actions across all five Office domains", () => {
    expect(isOfficeAgentDomain("docs")).toBe(true);
    expect(isOfficeAgentDomain("whiteboard")).toBe(true);
    expect(isOfficeAgentDomain("spaces")).toBe(false);

    expect(isOfficeMutatingAction("docs", "read")).toBe(false);
    expect(isOfficeMutatingAction("docs", "insert")).toBe(true);
    expect(isOfficeMutatingAction("sheets", "column_stats")).toBe(false);
    expect(isOfficeMutatingAction("sheets", "set_cells")).toBe(true);
    expect(isOfficeMutatingAction("slides", "render_slide")).toBe(false);
    expect(isOfficeMutatingAction("slides", "shape_add")).toBe(true);
    expect(isOfficeMutatingAction("canvas", "board_read")).toBe(false);
    expect(isOfficeMutatingAction("canvas", "write")).toBe(true);
    expect(isOfficeMutatingAction("whiteboard", "list")).toBe(false);
    expect(isOfficeMutatingAction("whiteboard", "add_mermaid")).toBe(true);
  });

  it("publishes and filters split-pane Office edit events by space, domain, and artifact", () => {
    const listener = vi.fn();
    const unsub = subscribeOfficeEditEvents(
      { spaceId: "sp-1", domain: "docs", artifactId: "doc-1" },
      listener,
    );

    publishOfficeEditEvent({
      spaceId: "sp-2",
      domain: "docs",
      artifactId: "doc-1",
      action: "insert",
      runId: "r1",
      timestamp: 1,
    });
    publishOfficeEditEvent({
      spaceId: "sp-1",
      domain: "sheets",
      artifactId: "doc-1",
      action: "set_cells",
      runId: "r2",
      timestamp: 2,
    });
    publishOfficeEditEvent({
      spaceId: "sp-1",
      domain: "docs",
      artifactId: "doc-1",
      action: "replace",
      runId: "r3",
      timestamp: 3,
    });

    expect(listener).toHaveBeenCalledTimes(1);
    expect(listener).toHaveBeenCalledWith(
      expect.objectContaining({
        spaceId: "sp-1",
        domain: "docs",
        artifactId: "doc-1",
        action: "replace",
      }),
    );

    unsub();
    publishOfficeEditEvent({
      spaceId: "sp-1",
      domain: "docs",
      artifactId: "doc-1",
      action: "insert",
      runId: "r4",
      timestamp: 4,
    });
    expect(listener).toHaveBeenCalledTimes(1);
  });
});
