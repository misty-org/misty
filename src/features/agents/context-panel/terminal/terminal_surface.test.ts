import { afterEach, expect, it, vi } from "vitest";

const owner = JSON.stringify(["me", "profile", "window", null]);
const group = JSON.stringify(["me", "profile", "window", "space"]);

afterEach(() => {
  sessionStorage.clear();
  vi.resetModules();
});

it("retains a detached client and a separate Space's view across a renderer reload", async () => {
  const { selectTerminalSurface, selectHerdrClient } = await import("./terminal_surface");
  const client = "tui-" + crypto.randomUUID();
  selectTerminalSurface(owner, "herdr");
  selectHerdrClient(owner, client, true);
  selectTerminalSurface(group, "shells");
  vi.resetModules();
  const { useTerminalSurface } = await import("./terminal_surface");
  expect(useTerminalSurface.getState()).toEqual({
    [owner]: { view: "herdr", client, detached: true },
    [group]: { view: "shells" },
  });
  expect(JSON.stringify(localStorage)).not.toContain(client);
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

it("remembers only the private-folder marker for local Herdr reconnect after a reload", async () => {
  const { selectHerdrClient } = await import("./terminal_surface");
  const local = "tui-" + crypto.randomUUID();
  const project = "tui-" + crypto.randomUUID();
  selectHerdrClient(owner, { id: local, folder: "" }, true);
  selectHerdrClient(group, { id: project, folder: "/approved" });
  const value = sessionStorage.getItem("misty.terminalSurfaces.v1")!;
  expect(value).not.toContain("/approved");
  const hints = JSON.parse(value);
  hints[group].scratch = "true";
  hints[group].folder = "/attacker";
  sessionStorage.setItem("misty.terminalSurfaces.v1", JSON.stringify(hints));
  vi.resetModules();
  const { useTerminalSurface } = await import("./terminal_surface");
  expect(useTerminalSurface.getState()).toEqual({
    [owner]: { view: "herdr", client: local, detached: true, folder: "" },
    [group]: { view: "herdr", client: project, detached: false },
  });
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
