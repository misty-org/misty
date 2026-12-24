import type { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { pasteIntoTerminal, registerTerminalViewer } from "./terminal_paste";

function viewer(bracketedPasteMode = true) {
  const element = document.body.appendChild(document.createElement("div"));
  const term = { element, modes: { bracketedPasteMode }, paste: vi.fn(), focus: vi.fn() };
  return { term, view: registerTerminalViewer("t", () => term as unknown as Terminal) };
}
afterEach(() => document.body.replaceChildren());

it("pastes the words without pressing Enter or ending the paste early", () => {
  const { term, view } = viewer();
  expect(pasteIntoTerminal("t", "one\u001b[201~\ntwo")).toBe(true);
  expect(term.paste).toHaveBeenCalledExactlyOnceWith("one[201~\ntwo");
  view.dispose();
  expect(pasteIntoTerminal("t", "again")).toBe(false);
});

it("waits for a program that takes pastes, in a terminal on screen", () => {
  const plain = viewer(false);
  expect(pasteIntoTerminal("t", "hi")).toBe(false);
  expect(plain.term.paste).not.toHaveBeenCalled();
  const hidden = viewer();
  hidden.term.element.hidden = true;
  expect(pasteIntoTerminal("t", "hi")).toBe(false);
  expect(hidden.term.paste).not.toHaveBeenCalled();
});
