import { beforeEach, describe, expect, it } from "vitest";
import { configureStartupPreference, resolveStartupRoute } from "./startup_route";

beforeEach(() => localStorage.clear());

describe("where Misty opens", () => {
  it("reopens the last Space page by default, and Spaces otherwise", () => {
    expect(resolveStartupRoute("/agents?agent=scout")).toBe("/spaces");
    expect(resolveStartupRoute("/spaces/team/files")).toBe("/spaces/team/files");
    expect(resolveStartupRoute("/settings")).toBe("/spaces");
  });

  it("opens Spaces when the last session isn't reopened", () => {
    configureStartupPreference({ reopenLastSession: false });
    expect(resolveStartupRoute("/agents")).toBe("/spaces");
  });

  it("only starts with a blank private draft on explicit opt-in in a Space", () => {
    const last = "/spaces/team/files";
    expect(resolveStartupRoute(last, true)).toBe(last);
    configureStartupPreference({ reopenLastSession: true, openPrivateDraft: true });
    expect(resolveStartupRoute(last, true)).toBe("/draft");
    expect(resolveStartupRoute(last, false)).toBe(last);
    configureStartupPreference({ reopenLastSession: false, openPrivateDraft: true });
    expect(resolveStartupRoute(last, true)).toBe("/draft");
    expect(resolveStartupRoute(last, false)).toBe("/spaces");
    localStorage.setItem("misty:startup-preference:v1", '{"openPrivateDraft":"true"}');
    expect(resolveStartupRoute(last, true)).toBe(last);
  });

  it("reads a damaged or partial preference as the default", () => {
    localStorage.setItem("misty:startup-preference:v1", "{not json");
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
    localStorage.setItem("misty:startup-preference:v1", JSON.stringify({}));
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
  });
});
