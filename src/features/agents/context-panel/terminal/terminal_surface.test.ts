import { afterEach, expect, it, vi } from "vitest";

const owner = JSON.stringify(["me", "profile", "window", null]);
const group = JSON.stringify(["me", "profile", "window", "space"]);

afterEach(() => {
  sessionStorage.clear();
  vi.resetModules();
});

it("ignores untrusted folders and paired ids in saved selections", async () => {
  sessionStorage.setItem(
    "misty.terminalSurfaces.v1",
    JSON.stringify({
      [owner]: {
        view: "malformed",
        client: "tui-paired-secret",
        folder: "/secret",
        detached: true,
      },
    }),
  );
  const { useTerminalSurface } = await import("./terminal_surface");
  expect(useTerminalSurface.getState()).toEqual({ [owner]: { view: "herdr" } });
});

it("keeps explicit Shells detach across reload without restoring commands or paired state", async () => {
  const { selectTerminalSurface } = await import("./terminal_surface");
  selectTerminalSurface(owner, "shells", true);
  const current = JSON.parse(sessionStorage.getItem("misty.terminalSurfaces.v1")!);
  current[group] = {
    view: "shells",
    shellsDetached: "true",
    folder: "/private",
    command: "do-not-run",
    client: "tui-paired-bad",
  };
  sessionStorage.setItem("misty.terminalSurfaces.v1", JSON.stringify(current));
  vi.resetModules();
  const { useTerminalSurface } = await import("./terminal_surface");
  expect(useTerminalSurface.getState()).toEqual({
    [owner]: { view: "shells", shellsDetached: true },
    [group]: { view: "shells" },
  });
});
