import { describe, expect, it } from "vitest";
import { dedicatedMode, isChatRoute, isLibraryRoute } from "./shell_modes";

describe("shell_modes", () => {
  it("keeps Bot and T3 thread routes in workbench instead of flipping to Chats", () => {
    expect(dedicatedMode("/spaces/s1/social/misty?conversation=c1&work=1")).toBe("workbench");
    expect(dedicatedMode("/spaces/s1/social/misty?conversation=c1&thread=t1")).toBe("workbench");
    expect(isChatRoute("/spaces/s1/social/misty?conversation=c1&work=1")).toBe(false);
    expect(isChatRoute("/spaces/s1/social/misty?conversation=c1&thread=t1")).toBe(false);
  });

  it("routes human chat and library paths to humans", () => {
    expect(dedicatedMode("/spaces/s1/social/misty?conversation=c1")).toBe("humans");
    expect(isChatRoute("/spaces/s1/social/misty?conversation=c1")).toBe(true);
    expect(dedicatedMode("/chats")).toBe("humans");
    expect(isChatRoute("/chats/dm-1")).toBe(true);
    expect(dedicatedMode("/library")).toBe("humans");
    expect(isLibraryRoute("/library")).toBe(true);
    expect(isLibraryRoute("/spaces/s1/artifacts")).toBe(true);
  });

  it("resolves /hub and trailing-slash /work routes to workbench", () => {
    expect(dedicatedMode("/hub")).toBe("workbench");
    expect(dedicatedMode("/hub?tab=connectors")).toBe("workbench");
    expect(dedicatedMode("/work/")).toBe("workbench");
  });
});
