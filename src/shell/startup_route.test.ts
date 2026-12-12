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

  it("reads a damaged or partial preference as the default", () => {
    localStorage.setItem("misty:startup-preference:v1", "{not json");
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
    localStorage.setItem("misty:startup-preference:v1", JSON.stringify({}));
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
  });
});
