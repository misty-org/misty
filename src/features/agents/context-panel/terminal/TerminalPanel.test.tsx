import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const close = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("./terminal_api", () => ({ terminalAPI: { close } }));
vi.mock("./TerminalView", () => ({
  TerminalView: (props: { id: string; cwd: string; onCloseTab(): void }) => (
    <div>
      Shell in {props.cwd}
      <button type="button" onClick={props.onCloseTab}>
        Exit shell
      </button>
    </div>
  ),
}));

import TerminalPanel from "./TerminalPanel";
import { useTerminalStore } from "./terminal_store";

const tabs = () => useTerminalStore.getState().tabsByChat.c1 ?? [];

beforeEach(() => {
  close.mockClear();
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {}, launchTabs: {} });
});
afterEach(cleanup);

describe("TerminalPanel", () => {
  it("opens a first terminal in the folder", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    expect(tabs()).toHaveLength(1);
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
  });

  it("shows the terminal picked for the chat", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    const first = tabs()[0]!.id;
    act(() => void useTerminalStore.getState().newTab("c1", "/other"));
    expect(screen.getByText("Shell in /other")).toBeTruthy();
    act(() => useTerminalStore.getState().selectTab("c1", first));
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
  });

  it("closes a terminal when its shell exits, and opens a fresh one", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    const first = tabs()[0]!.id;
    fireEvent.click(screen.getByRole("button", { name: "Exit shell" }));
    expect(close).toHaveBeenCalledTimes(1);
    expect(tabs()).toHaveLength(1);
    expect(tabs()[0]!.id).not.toBe(first);
  });
});
