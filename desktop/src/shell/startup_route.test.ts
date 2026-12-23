import { beforeEach, describe, expect, it } from "vitest";
import { configureStartupPreference, resolveStartupRoute } from "./startup_route";

beforeEach(() => localStorage.clear());

describe("where Misty opens", () => {
  it("reopens the last Space or Work page by default, and Work otherwise", () => {
    expect(resolveStartupRoute("/agents?agent=scout")).toBe("/work");
    expect(resolveStartupRoute("/spaces/team/files")).toBe("/spaces/team/files");
    expect(resolveStartupRoute("/work")).toBe("/work");
    expect(resolveStartupRoute("/files")).toBe("/files");
    expect(resolveStartupRoute("/settings")).toBe("/work");
  });

  it("opens Work when the last session isn't reopened", () => {
    configureStartupPreference({ reopenLastSession: false });
    expect(resolveStartupRoute("/agents")).toBe("/work");
  });

  it("reads a damaged or partial preference as the default", () => {
    localStorage.setItem("misty:startup-preference:v1", "{not json");
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
    localStorage.setItem("misty:startup-preference:v1", JSON.stringify({}));
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
  });
});
