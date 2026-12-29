import { beforeEach, describe, expect, it } from "vitest";
import { configureStartupPreference, resolveStartupRoute } from "./startup_route";

beforeEach(() => localStorage.clear());

describe("where Misty opens", () => {
  it("reopens the last Space or Build page by default, and Build otherwise", () => {
    expect(resolveStartupRoute("/agents?agent=scout")).toBe("/build");
    expect(resolveStartupRoute("/spaces/team/files")).toBe("/spaces/team/files");
    expect(resolveStartupRoute("/build")).toBe("/build");
    expect(resolveStartupRoute("/work")).toBe("/work");
    expect(resolveStartupRoute("/bots")).toBe("/bots");
    expect(resolveStartupRoute("/calendar")).toBe("/calendar");
    expect(resolveStartupRoute("/memory")).toBe("/build");
    expect(resolveStartupRoute("/files")).toBe("/files");
    expect(resolveStartupRoute("/settings")).toBe("/build");
  });

  it("opens Build when the last session isn't reopened", () => {
    configureStartupPreference({ reopenLastSession: false });
    expect(resolveStartupRoute("/agents")).toBe("/build");
  });

  it("reads a damaged or partial preference as the default", () => {
    localStorage.setItem("misty:startup-preference:v1", "{not json");
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
    localStorage.setItem("misty:startup-preference:v1", JSON.stringify({}));
    expect(resolveStartupRoute("/spaces/team")).toBe("/spaces/team");
  });
});
