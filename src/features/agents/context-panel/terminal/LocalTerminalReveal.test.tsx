import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { api } from "./ModeTerminal.fixture";
import { ModeTerminal } from "./ModeTerminal";
import { controlResourceSession, readResourceSessions } from "./resource_sessions";
import { selectTerminalSurface } from "./terminal_surface";
import { openLinkedTerminal } from "./mode_launch";
import type { PairedShell } from "./paired_terminal";

const scope = JSON.stringify(["account", "profile", "window", null]);
const local = { id: "mode-terminal-one", folder: "/fixture", shown: true, running: true };
const disconnect = vi.hoisted(() => vi.fn());
vi.mock("./PairedTerminal", async () => {
  const { useEffect } = await import("react");
  return {
    default: function Pair({
      shell,
      onSelect,
      onPick,
    }: {
      shell?: PairedShell;
      onSelect(s: PairedShell): void;
      onPick(open: boolean): void;
    }) {
      useEffect(() => {
        if (shell)
          return () => {
            disconnect(shell.id);
          };
      }, [shell]);
      if (shell) return <div>Connected to Studio</div>;
      return (
        <button
          type="button"
          onClick={() => {
            onSelect({
              machine: { id: "machine", name: "Studio" },
              id: "remote",
              folder: "/remote",
              scope,
            });
            onPick(false);
          }}
        >
          Connect Studio
        </button>
      );
    },
  };
});

async function connect() {
  api.signedIn.mockReturnValue(true);
  api.modeTabs.mockResolvedValue([local]);
  selectTerminalSurface(scope, "shells");
  render(<ModeTerminal scope={scope} />);
  await screen.findByText("Attached to " + local.id);
  fireEvent.click(screen.getByRole("button", { name: "Choose computer" }));
  fireEvent.click(await screen.findByText("Connect Studio"));
  expect(screen.getByText("Connected to Studio")).toBeTruthy();
}

it("reveals an authorized local session over the same window's paired viewer without closing either PTY", async () => {
  await connect();
  const [target] = await readResourceSessions(scope);
  const reveal = (owner: string, current = true) =>
    controlResourceSession(owner, target!, "reveal", () => current);
  for (const key of [
    ["other", "profile", "window", null],
    ["account", "other", "window", null],
    ["account", "profile", "other", null],
    ["account", "profile", "window", "space"],
  ]) {
    await act(async () => reveal(JSON.stringify(key)));
  }
  await act(async () => reveal(scope, false));
  api.modeTabs.mockResolvedValueOnce([{ ...local, folder: "/revoked" }]);
  await expect(reveal(scope)).rejects.toThrow("no longer available");
  expect(disconnect).not.toHaveBeenCalled();
  expect(screen.getByText("Connected to Studio")).toBeTruthy();
  await act(async () => reveal(scope));
  await screen.findByText("Attached to " + local.id);
  expect(screen.queryByText("Connected to Studio")).toBeNull();
  expect(disconnect).toHaveBeenCalledExactlyOnceWith("remote");
  expect(api.close).not.toHaveBeenCalled();
  expect(api.open).not.toHaveBeenCalled();
});

it("keeps a paired destination on passive local selection but switches on an explicit local launch", async () => {
  await connect();
  act(() => selectTerminalSurface(scope, "shells"));
  expect(screen.getByText("Connected to Studio")).toBeTruthy();
  await act(async () => {
    await openLinkedTerminal(scope, "/fixture");
  });
  expect(screen.queryByText("Connected to Studio")).toBeNull();
  expect(disconnect).toHaveBeenCalledOnce();
  expect(api.close).not.toHaveBeenCalled();
  expect(api.open).toHaveBeenCalledOnce();
});
