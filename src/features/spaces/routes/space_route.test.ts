import { describe, expect, it } from "vitest";
import { renamedSectionPath } from "./space_route";

describe("renamed sections", () => {
  it.each([
    ["/spaces/s1/explore", "/spaces/s1/home"],
    ["/spaces/s1/hub", "/spaces/s1/tasks"],
    ["/spaces/s1/core", "/spaces/s1/ai"],
    ["/spaces/s1/orchestrator", "/spaces/s1/ai"],
  ])("%s opens %s", (old, current) => {
    expect(renamedSectionPath(old)).toBe(current);
  });

  it.each([
    "/spaces/s1/agents",
    "/spaces/s1/files",
    "/spaces/s1/chat",
    "/spaces/s1",
    "/agents/library",
  ])("%s is left as it is", (path) => {
    expect(renamedSectionPath(path)).toBeNull();
  });
});
