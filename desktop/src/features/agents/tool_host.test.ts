import { afterEach, expect, it, vi } from "vitest";
import { focusFileOpener, openInWorkspace } from "./tool_host";

const release: (() => void)[] = [];
afterEach(() => release.splice(0).forEach((stop) => stop()));

it("asks the focused workspace to open a file and reports one it can't", () => {
  expect(openInWorkspace("/repo/a.ts")).toBe(false);
  const open = vi.fn((path: string) => path.startsWith("/repo/"));
  release.push(focusFileOpener(open));
  expect(openInWorkspace("/repo/a.ts", 4)).toBe(true);
  expect(open).toHaveBeenCalledWith("/repo/a.ts", 4);
  expect(openInWorkspace("/elsewhere/a.ts")).toBe(false);
});
