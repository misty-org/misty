import { EditorView } from "@codemirror/view";
import { acceptChunk, getChunks, rejectChunk } from "@codemirror/merge";
import { ExternalChange } from "@uiw/react-codemirror";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  agentReviewExtension,
  modelEdit,
  reviewedOriginal,
  setReviewedOriginal,
} from "./agent_review_extension";

const applyChange = (at: EditorView, find: string, insert: string) => {
  const from = at.state.doc.toString().indexOf(find);
  at.dispatch({ changes: { from, to: from + find.length, insert } });
};
/** The same numbers on every run. */
const numbers = (seed: number) => () => (seed = (seed * 48271) % 2147483647);

let view: EditorView;
const onEdited = vi.fn();
const onUndone = vi.fn();
function review(original: string, doc: string, whole = false) {
  view = new EditorView({
    doc,
    extensions: agentReviewExtension({ original, whole, onEdited, onUndone }),
    parent: document.body,
  });
}
const count = () => getChunks(view.state)!.chunks.length;
afterEach(() => {
  view.destroy();
  vi.clearAllMocks();
});

describe("reviewing in the editor", () => {
  const original = "one\ntwo\nthree\nfour\nfive\n";
  const edited = "ONE\ntwo\nthree\nfour\nFIVE\n";

  it("leaves the person's own typing out of the review", () => {
    review(original, edited);
    applyChange(view, "three", "three and more");
    expect(count()).toBe(2);
    expect(reviewedOriginal(view)).toBe("one\ntwo\nthree and more\nfour\nfive\n");
    expect(onEdited).toHaveBeenLastCalledWith(reviewedOriginal(view), view.state.doc.toString(), 2);
  });

  it("keeps typing in an agent's line with that change", () => {
    review(original, edited);
    applyChange(view, "ONE", "ONE!");
    expect(count()).toBe(2);
    expect(reviewedOriginal(view)).toBe(original);
  });

  it("counts down with every Keep and Undo, and tells what to take off the disk", () => {
    review(original, edited);
    acceptChunk(view, 0);
    expect(onEdited).toHaveBeenLastCalledWith("ONE\ntwo\nthree\nfour\nfive\n", edited, 1);
    expect(onUndone).not.toHaveBeenCalled();
    rejectChunk(view, view.state.doc.line(5).from);
    expect(onUndone).toHaveBeenCalledWith(edited, "ONE\ntwo\nthree\nfour\nfive\n");
    expect(count()).toBe(0);
  });

  it("adds a model's edit to the review and ignores what comes from outside", () => {
    review(original, original);
    view.dispatch({
      changes: { from: 0, to: 3, insert: "ONE" },
      annotations: modelEdit.of(true),
    });
    expect(onEdited).toHaveBeenLastCalledWith(original, view.state.doc.toString(), 1);
    onEdited.mockClear();
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: edited },
      annotations: ExternalChange.of(true),
    });
    expect(onEdited).not.toHaveBeenCalled();
    setReviewedOriginal(view, edited);
    expect(count()).toBe(0);
  });

  it("offers no buttons inside a new file", () => {
    review("", "new\n", true);
    expect(view.dom.querySelector(".cm-chunkButtons button")).toBeNull();
    view.destroy();
    review(original, edited);
    const labels = [...view.dom.querySelectorAll(".cm-chunkButtons button")].map(
      (button) => button.textContent,
    );
    expect(labels.slice(0, 2)).toEqual(["Keep", "Undo"]);
  });

  it("never loses typed text when everything left is undone", () => {
    const random = numbers(7);
    for (let round = 0; round < 60; round++) {
      review(original.repeat(3), original.repeat(3).replace(/two/g, "TWO"));
      for (let step = 0; step < 6; step++) {
        const line = view.state.doc.line(1 + (random() % view.state.doc.lines));
        if (/two|TWO/.test(line.text)) continue;
        view.dispatch({ changes: { from: line.to, insert: `+${step}` } });
      }
      const expected = view.state.doc.toString().replace(/TWO/g, "two");
      expect(reviewedOriginal(view)).toBe(expected);
      view.destroy();
    }
    review("", "");
  });
});
