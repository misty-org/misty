import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Compartment } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useEffect, useRef, useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const notify = vi.hoisted(() => vi.fn());
const key = vi.hoisted(() => ({ has: true }));
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify }));
vi.mock("./editor_ai_settings", async (original) => ({
  ...(await original<object>()),
  useOpenRouterHasKey: () => key.has,
}));

import { useEditorCodeAi } from "./EditorCodeAiHost";
import {
  agentChanged,
  finishAgentReview,
  getAgentReview,
} from "@misty/work/project/agent_review_store";
import { getChunks } from "@codemirror/merge";

const review = { undo: vi.fn(async () => {}), undoAll: vi.fn(async () => {}), keepAll: vi.fn() };
const fallback = vi.fn();
let view: EditorView;

function Host({ doc }: { doc: string }) {
  const parent = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState<EditorView | null>(null);
  const [slot] = useState(() => new Compartment());
  useEffect(() => {
    view = new EditorView({ doc, extensions: slot.of([]), parent: parent.current! });
    setShown(view);
    return () => view.destroy();
  }, [doc, slot]);
  const ai = useEditorCodeAi({
    view: shown,
    reviewPath: "/w/a.ts",
    relative: "a.ts",
    workspaceRoot: "/w",
    readOnly: false,
    review,
    onInlineEditFallback: fallback,
  });
  useEffect(() => {
    shown?.dispatch({ effects: slot.reconfigure(ai.extensions) });
  }, [ai.extensions, shown, slot]);
  return (
    <>
      {ai.topSlot}
      {ai.headerExtra}
      <div ref={parent} />
    </>
  );
}

const doc = "one\ntwo\nthree\n";
let answer: (reply: { text: string; truncated?: boolean }) => void;

/** Selects the second line and asks for a change. */
async function ask() {
  render(<Host doc={doc} />);
  await vi.waitFor(() => expect(screen.getByLabelText("Inline edit")).toBeTruthy());
  await act(async () => void (await import("./editor_ai_bundle")));
  await act(async () => view.dispatch({ selection: { anchor: 4, head: 7 } }));
  fireEvent.click(screen.getByLabelText("Inline edit"));
  const box = await screen.findByRole("textbox", { name: /edit/i });
  fireEvent.change(box, { target: { value: "shout" } });
  await act(async () => void fireEvent.keyDown(box, { key: "Enter" }));
  return box;
}
const reply = (text: string, truncated = false) => act(async () => answer({ text, truncated }));

// The test page has no layout for the code editor to measure.
Range.prototype.getClientRects = () => [] as unknown as DOMRectList;

beforeEach(() => {
  key.has = true;
  invoke.mockReset().mockImplementation((command: string) =>
    command === "editor_openrouter_complete"
      ? new Promise((resolve) => {
          answer = ({ text, truncated }) => resolve({ text, model: "m", truncated: !!truncated });
        })
      : Promise.resolve(),
  );
});
afterEach(() => {
  cleanup();
  finishAgentReview("/w/a.ts");
  vi.clearAllMocks();
});

it("replaces the right code when the person typed above it, and puts it up for review", async () => {
  await ask();
  act(() => view.dispatch({ changes: { from: 0, insert: "zero\n" } }));
  await reply("TWO");
  expect(view.state.doc.toString()).toBe("zero\none\nTWO\nthree\n");
  expect(getAgentReview("/w/a.ts")).toMatchObject({ base: "zero\none\ntwo\nthree\n", changes: 1 });
  await vi.waitFor(() => expect(getChunks(view.state)?.chunks).toHaveLength(1));
});

it("replaces nothing when that code changed meanwhile", async () => {
  await ask();
  act(() => view.dispatch({ changes: { from: 5, insert: "!" } }));
  await reply("TWO");
  expect(view.state.doc.toString()).toBe("one\nt!wo\nthree\n");
  expect(screen.getByText(/That code has changed/)).toBeTruthy();
  expect(getAgentReview("/w/a.ts")).toBeUndefined();
});

it.each([
  ["empty", "", false],
  ["cut short", "TW", true],
])("refuses a reply that is %s", async (_name, text, truncated) => {
  await ask();
  await reply(text, truncated);
  expect(view.state.doc.toString()).toBe(doc);
  expect(getAgentReview("/w/a.ts")).toBeUndefined();
});

it("stops the request with Escape", async () => {
  const box = await ask();
  await act(async () => void fireEvent.keyDown(box, { key: "Escape" }));
  expect(invoke).toHaveBeenCalledWith("editor_openrouter_cancel", expect.anything());
  await reply("TWO");
  expect(view.state.doc.toString()).toBe(doc);
  expect(screen.queryByRole("textbox", { name: /edit/i })).toBeNull();
});

it("says that the request waits in the message box when there is no key", async () => {
  key.has = false;
  await ask();
  expect(invoke).not.toHaveBeenCalled();
  expect(fallback).toHaveBeenCalledWith(
    expect.objectContaining({ path: "a.ts", startLine: 2, text: "two", instruction: "shout" }),
  );
  expect(notify).toHaveBeenCalledWith({
    message: "Your request is waiting in your agent’s message box. Send it there.",
  });
});

it("follows typing with the review and shows what is left to decide", async () => {
  agentChanged("/w/a.ts", doc, "ONE\ntwo\nthree\n");
  render(<Host doc={"ONE\ntwo\nthree\n"} />);
  await vi.waitFor(() => expect(getChunks(view.state)?.chunks).toHaveLength(1));
  act(() => view.dispatch({ changes: { from: 7, insert: "!" } }));
  expect(getAgentReview("/w/a.ts")).toMatchObject({ base: "one\ntwo!\nthree\n", changes: 1 });
  expect(getChunks(view.state)?.chunks).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Undo all" }));
  expect(review.undoAll).toHaveBeenCalled();
});
