import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TerminalCopyMode } from "./TerminalCopyMode";
import { copyRange, moveCursor, searchOffsets } from "./copy_mode";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

async function mount() {
  const read = vi.fn(async () => "alpha first\r\nbeta second\r\nalpha third\r\n");
  const onExit = vi.fn();
  const writeText = vi.fn(async () => {});
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  render(<TerminalCopyMode read={read} onExit={onExit} />);
  const area = await screen.findByLabelText<HTMLTextAreaElement>("Terminal scrollback");
  const keys = (...commands: string[]) => {
    for (const key of commands) fireEvent.keyDown(area, { key });
  };
  return { area, keys, read, onExit, writeText };
}

it("selects whole lines in either direction and copies only on explicit request", async () => {
  const { area, keys, onExit, writeText, read } = await mount();
  expect(document.activeElement).toBe(area);
  keys("V", "k");
  expect(writeText).not.toHaveBeenCalled();
  keys("y");
  await Promise.resolve();
  expect(onExit).toHaveBeenCalledOnce();
  expect(writeText).toHaveBeenCalledExactlyOnceWith("beta second\nalpha third");
  expect(read).toHaveBeenCalledOnce();
});

it("clears selection before exiting on Escape and accepts character-wise motion", async () => {
  const { area, keys, onExit, writeText } = await mount();
  keys("g", "v", "l", "l");
  expect(area.value.slice(area.selectionStart, area.selectionEnd)).toEqual("alp");
  keys("Escape");
  expect(area.selectionStart).toEqual(area.selectionEnd);
  expect(onExit).not.toHaveBeenCalled();
  keys("Escape");
  expect(onExit).toHaveBeenCalledOnce();
  expect(writeText).not.toHaveBeenCalled();
});

it("searches backward, repeats in both directions, wraps and copies the current match", async () => {
  const { area, keys, writeText } = await mount();
  keys("?");
  const search = screen.getByLabelText("Search scrollback");
  expect(document.activeElement).toBe(search);
  fireEvent.change(search, { target: { value: "alpha" } });
  fireEvent.keyDown(search, { key: "Enter" });
  expect(document.activeElement).toBe(area);
  expect(area.selectionStart).toBe(0);
  keys("n");
  expect(area.selectionStart).toBe(area.value.lastIndexOf("alpha"));
  keys("N");
  expect(area.selectionStart).toBe(0);
  keys("Enter");
  expect(writeText).toHaveBeenCalledExactlyOnceWith("alpha");
});

it("surfaces a rejected read with no prior transcript", async () => {
  const read = vi.fn(async () => {
    throw new Error("That terminal has closed.");
  });
  render(<TerminalCopyMode read={read} onExit={vi.fn()} />);
  expect(await screen.findByText(/That terminal has closed/)).toBeTruthy();
  expect(screen.queryByLabelText("Terminal scrollback")).toBeNull();
});

it("moves in words, lines and pages without splitting a Unicode code point", () => {
  const text = "a.🐈 d\n   b\nc\nd\ne";
  expect(moveCursor(text, 2, "l", 5)).toBe(4);
  expect(moveCursor(text, 4, "h", 5)).toBe(2);
  expect(copyRange(text, { offset: 2, linewise: false }, 2)).toEqual([2, 4]);
  expect(moveCursor(text, 0, "w", 5)).toBe(1);
  expect(moveCursor(text, 0, "W", 5)).toBe(5);
  expect(moveCursor(text, 7, "^", 5)).toBe(10);
  expect(moveCursor(text, 0, "Ctrl+f", 5)).toBe(text.indexOf("\nd") + 1);
  expect(moveCursor(text, text.length - 1, "Ctrl+u", 5)).toBe(text.indexOf("c"));
  expect(searchOffsets("a.* a.*", ".*")).toEqual([1, 5]);
});
