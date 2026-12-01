import { describe, expect, it } from "vitest";
import { renamedSectionPath } from "./space_route";

describe("the Library, then Media, became Files", () => {
  it.each([
    ["/spaces/s1/library", "/spaces/s1/files"],
    ["/spaces/s1/media", "/spaces/s1/files"],
    ["/spaces/s1/library/anything", "/spaces/s1/files/anything"],
    ["/spaces/s1/agents", "/spaces/s1/explore"],
  ])("%s opens %s", (old, current) => {
    expect(renamedSectionPath(old)).toBe(current);
  });

  it.each(["/spaces/s1/files", "/spaces/s1/chat", "/spaces/s1", "/agents/library"])(
    "%s is left as it is",
    (path) => {
      expect(renamedSectionPath(path)).toBeNull();
    },
  );
});
