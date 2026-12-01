import { beforeEach, describe, expect, it } from "vitest";
import {
  configureStartupPreference,
  resolveStartupRoute,
  startupViewOption,
  startupViewStoredIndex,
} from "./startup_route";

beforeEach(() => localStorage.clear());

describe("where Misty opens", () => {
  it("reopens the last Space or agent page by default, and Spaces otherwise", () => {
    expect(resolveStartupRoute("/agents?agent=scout")).toBe("/agents?agent=scout");
    expect(resolveStartupRoute("/spaces/team/files")).toBe("/spaces/team/files");
    expect(resolveStartupRoute("/settings")).toBe("/spaces");
  });

  it("opens the chosen page when the last session isn't reopened", () => {
    configureStartupPreference({ reopenLastSession: false, startupViewIndex: 2 });
    expect(resolveStartupRoute("/spaces/team")).toBe("/agents");
    configureStartupPreference({ reopenLastSession: false, startupViewIndex: 9 });
    expect(resolveStartupRoute("/agents")).toBe("/spaces");
  });

  it("reads a damaged or partial preference as the default", () => {
    localStorage.setItem("misty:startup-preference:v1", "{not json");
    expect(resolveStartupRoute("/agents")).toBe("/agents");
    localStorage.setItem("misty:startup-preference:v1", JSON.stringify({ startupViewIndex: "x" }));
    expect(resolveStartupRoute("/files")).toBe("/spaces");
  });

  it("maps the setting's choices to what is stored and back", () => {
    expect(startupViewStoredIndex(1)).toBe(2);
    expect(startupViewStoredIndex(7)).toBe(0);
    expect(startupViewOption(2)).toBe(1);
    expect(startupViewOption(1)).toBe(0);
  });
});
