import { expect, it } from "vitest";
import { hubPlace } from "./hub_parts";

it("reads the part, its list and the section a link asked for", () => {
  expect(hubPlace("/hub")).toEqual({ part: "extensions", view: "installed", at: undefined });
  expect(hubPlace("/hub?part=storage&at=files-s3")).toEqual({
    part: "storage",
    view: "installed",
    at: "files-s3",
  });
  expect(hubPlace("/hub?part=extensions&at=mcp-servers").view).toBe("servers");
  expect(hubPlace("/hub?at=maintenance").part).toBe("health");
  expect(hubPlace("/hub?at=worktrees&row=Managed+worktrees")).toMatchObject({
    part: "git",
    at: "worktrees",
    row: "Managed worktrees",
  });
});

it("keeps the addresses from before the Hub had parts", () => {
  expect(hubPlace("?tab=available")).toEqual({
    part: "extensions",
    view: "available",
    at: undefined,
  });
  expect(hubPlace("/hub?tab=mcp").view).toBe("servers");
  expect(hubPlace("?tab=skills").view).toBe("installed");
  expect(hubPlace("/hub?part=nowhere&at=nothing")).toEqual({
    part: "extensions",
    view: "installed",
    at: undefined,
  });
});
