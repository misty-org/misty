import { cleanup, fireEvent, render, screen } from "@testing-library/react";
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

const tabs = () => screen.getAllByRole("tab");

beforeEach(() => {
  close.mockClear();
  useTerminalStore.setState({ tabsByChat: {}, activeByChat: {}, launchTabs: {} });
});
afterEach(cleanup);

describe("TerminalPanel", () => {
  it("opens a first terminal in the folder and adds more", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    expect(tabs()).toHaveLength(1);
    expect(screen.getByText("Shell in /repo")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    expect(tabs()).toHaveLength(2);
    expect(tabs()[1]!.getAttribute("aria-selected")).toBe("true");
    fireEvent.click(tabs()[0]!);
    expect(tabs()[0]!.getAttribute("aria-selected")).toBe("true");
  });

  it("renames a terminal by double-clicking its name", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    fireEvent.doubleClick(tabs()[0]!.firstElementChild!);
    const field = screen.getByLabelText("Terminal name");
    fireEvent.change(field, { target: { value: "Server" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(screen.getByText("Server")).toBeTruthy();
    fireEvent.doubleClick(screen.getByText("Server"));
    fireEvent.change(screen.getByLabelText("Terminal name"), { target: { value: "Nope" } });
    fireEvent.keyDown(screen.getByLabelText("Terminal name"), { key: "Escape" });
    expect(screen.getByText("Server")).toBeTruthy();
    fireEvent.doubleClick(screen.getByText("Server"));
    fireEvent.change(screen.getByLabelText("Terminal name"), { target: { value: "Logs" } });
    fireEvent.blur(screen.getByLabelText("Terminal name"));
    expect(screen.getByText("Logs")).toBeTruthy();
  });

  it("closes a terminal from its tab or when its shell exits", () => {
    render(<TerminalPanel chat="c1" folder="/repo" />);
    fireEvent.click(screen.getByRole("button", { name: "New terminal" }));
    fireEvent.click(screen.getAllByRole("button", { name: "Close terminal" })[0]!);
    expect(tabs()).toHaveLength(1);
    expect(close).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Exit shell" }));
    expect(close).toHaveBeenCalledTimes(2);
    expect(tabs()).toHaveLength(1);
  });
});
