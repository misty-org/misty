import { dispatchShortcutEvent } from "@/features/shortcuts";
import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { resetMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  captureAssistantTextSelection,
  citationSource,
  resolveAssistantCitationRange,
  revealCitation,
} from "./assistant_selection";
import { createAssistantTextSelector, findAssistantCitationText } from "./citation_text";
import { AssistantSelectionToolbar } from "./AssistantSelectionToolbar";
import { ThreadCitations, useThreadCitations } from "./ThreadCitations";
import { isSelectionRectVisible, resolveSelectionToolbarPosition } from "./selection_actions";

afterEach(() => {
  document.getSelection()?.removeAllRanges();
  cleanup();
  resetMistyDraftAttachments("");
});

function pane() {
  const { container } = render(
    <main className="agent-conversation-scroll">
      <article className="agent-message-assistant" data-state="completed" data-message-id="m1">
        <div data-assistant-citation-source="part1">
          <p>
            Alpha <b>quoted words</b> finish
          </p>
          <button type="button">Ignore</button>
          <span hidden>private</span>
          <p>Beta</p>
        </div>
        <div data-assistant-citation-source="part2">
          <p>quoted words</p>
        </div>
      </article>
    </main>,
  );
  const root = container.querySelector("main")!;
  const part = root.querySelector<HTMLElement>("[data-assistant-citation-source]")!;
  const start = root.querySelector("b")!.firstChild!;
  const end = part.querySelector("p:last-child")!.firstChild!;
  const collect = (from = start, to = start) => {
    const range = document.createRange();
    range.setStart(from, 0);
    range.setEnd(to, to.textContent!.length);
    const selection = document.getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
    return captureAssistantTextSelection(root, selection);
  };
  return { root, start, end, part, collect };
}

it("captures just the selected Markdown with block boundaries and no private controls", () => {
  const { root, start, end, part, collect } = pane();
  const selected = collect(start, end)!;
  expect(selected.source).toBe(part);
  expect(selected.selector.text).toBe("quoted words finish\nBeta");
  expect(selected.selector.prefix).toBe("Alpha ");
  expect(collect(root.querySelector("button")!.firstChild!)).toBeNull();
  expect(
    collect(start, root.querySelector("[data-assistant-citation-source=part2] p")!.firstChild!),
  ).toBeNull();
});

it("matches the referenced segment only in the current split pane and rejects hidden or live replies", () => {
  const other = pane();
  const { root, part, collect } = pane();
  const captured = collect()!;
  const citation = citationSource(root, part, captured.selector)!;
  expect(citation.messageId).toBe("m1");
  expect(citation.segment).toBe("part1");
  expect(citationSource(other.root, part, captured.selector)).toBeUndefined();
  expect(revealCitation(root, citation)).toBe(true);
  expect(document.getSelection()?.anchorNode).toBe(part.querySelector("b")!.firstChild);
  part.parentElement!.dataset.state = "running";
  expect(revealCitation(root, citation)).toBe(false);
  part.parentElement!.dataset.state = "completed";
  root.hidden = true;
  expect(revealCitation(root, citation)).toBe(false);
});

it("restores references after formatting changes and refuses ambiguous excerpts", () => {
  const { part, collect } = pane();
  const captured = collect()!;
  part.prepend("quoted words / ");
  part.querySelector("b")!.textContent = "quoted   words";
  expect(resolveAssistantCitationRange(part, captured.selector)?.toString()).toBe("quoted   words");
  const selector = createAssistantTextSelector("foo", 0, 3)!;
  expect(findAssistantCitationText("foo foo", selector)).toBeNull();
});

it("keeps existing replies, dedupes repeated citations, and isolates the draft by Space and thread", () => {
  const { root, part, collect } = pane();
  const citation = citationSource(root, part, collect()!.selector)!;
  const { result, rerender } = renderHook((scope: string) => useThreadCitations(scope), {
    initialProps: "space-a:thread",
  });
  act(() => result.current.setReply("other reply", true));
  act(() => result.current.cite(citation));
  act(() => result.current.cite(citation));
  expect(result.current.target?.text).toBe("other reply\n\nquoted words");
  expect(result.current.target?.quotes).toHaveLength(2);
  rerender("space-b:thread");
  expect(result.current.target).toBeUndefined();
  rerender("space-a:thread");
  render(
    <ThreadCitations
      agentName="Guide"
      target={result.current.target}
      remove={result.current.remove}
      root={{ current: root.parentElement }}
    />,
  );
  document.getSelection()?.removeAllRanges();
  fireEvent.click(screen.getByRole("button", { name: "Show cited text" }));
  expect(document.getSelection()?.toString()).toBe("quoted words");
  fireEvent.click(screen.getAllByRole("button", { name: "Cancel reply" })[1]);
  expect(result.current.target).toEqual({ text: "other reply", mine: true });
  act(() => result.current.remove(0));
  expect(result.current.target).toBeUndefined();
});

it("fits the action above a selected line and refuses selections hidden below the composer", () => {
  const bounds = { left: 240, right: 430, top: 28, bottom: 310 };
  const position = resolveSelectionToolbarPosition({
    bounds,
    viewport: { width: 700, height: 500 },
    selection: { top: 120, bottom: 134 },
    anchorLeft: 400,
    size: { width: 95, height: 40 },
  });
  expect(position.x + 95).toBeLessThan(bounds.right);
  expect(position.y + 40).toBeLessThan(120);
  expect(isSelectionRectVisible({ left: 280, right: 320, top: 320, bottom: 336 }, [bounds])).toBe(
    false,
  );
});

it("recovers annotations across pane remounts and ignores stale writes after sign-out", () => {
  resetMistyDraftAttachments("a");
  const { root, part, collect } = pane();
  const citation = citationSource(root, part, collect()!.selector)!;
  const first = renderHook(() => useThreadCitations("a:space:thread"));
  act(() => first.result.current.cite(citation));
  const quote = first.result.current.target!.quotes![0]!;
  act(() => first.result.current.annotate(quote, "  follow up  "));
  act(() => first.result.current.annotate(quote, "obsolete"));
  const old = first.result.current;
  first.unmount();
  const second = renderHook(() => useThreadCitations("a:space:thread"));
  expect(second.result.current.target!.quotes![0]).toEqual({ ...quote, comment: "follow up" });
  act(() => {
    resetMistyDraftAttachments("b");
    resetMistyDraftAttachments("a");
    old.cite(citation);
  });
  expect(second.result.current.target).toBeUndefined();
});

it("edits an excerpt note without submitting, and cancels or removes it independently", async () => {
  resetMistyDraftAttachments("a");
  const { root, part, collect } = pane();
  const citation = citationSource(root, part, collect()!.selector)!;
  const { result } = renderHook(() => useThreadCitations("a:space:thread"));
  act(() => result.current.cite(citation));
  function Preview() {
    const { target, remove, annotate } = useThreadCitations("a:space:thread");
    return (
      <ThreadCitations
        agentName="Guide"
        target={target}
        remove={remove}
        annotate={annotate}
        root={{ current: root.parentElement }}
      />
    );
  }
  render(<Preview />);
  const open = async (name: string) => {
    fireEvent.click(screen.getByRole("button", { name }));
    return screen.findByRole("textbox", { name: "Comment on selected text" });
  };
  const input = await open("Add comment");
  fireEvent.change(input, { target: { value: "x".repeat(8001) } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(screen.getByRole("alert").textContent).toContain("8,000");
  fireEvent.change(input, { target: { value: "First\nSecond" } });
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  fireEvent.keyDown(input, { key: "Enter", repeat: true });
  expect(result.current.target?.quotes?.[0].comment).toBeUndefined();
  fireEvent.keyDown(input, { key: "Enter" });
  expect(result.current.target?.quotes?.[0].comment).toBe("First\nSecond");
  const edit = await open("Edit comment");
  fireEvent.change(edit, { target: { value: "discard this" } });
  fireEvent.keyDown(edit, { key: "Escape" });
  expect(result.current.target?.quotes?.[0].comment).toBe("First\nSecond");
  const remove = await open("Edit comment");
  fireEvent.change(remove, { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Remove comment" }));
  expect(result.current.target?.quotes?.[0].comment).toBeUndefined();
  expect(result.current.target?.text).toBe("quoted words");
});

it("moves focus to side chat even when WebKit skips buttons on Tab and stages only the excerpt", async () => {
  const { root, part, collect } = pane();
  const bounds = { left: 0, right: 194, top: 0, bottom: 420, width: 194, height: 420 } as DOMRect;
  const line = { left: 28, right: 94, top: 102, bottom: 122, width: 66, height: 20 } as DOMRect;
  root.getBoundingClientRect = () => bounds;
  for (const node of root.querySelectorAll("*")) node.getBoundingClientRect = () => bounds;
  part.getClientRects = () => [line] as unknown as DOMRectList;
  const old = Object.getOwnPropertyDescriptor(Range.prototype, "getClientRects");
  Object.defineProperty(Range.prototype, "getClientRects", {
    configurable: true,
    value: () => [line],
  });
  try {
    const side = vi.fn(() => true);
    const cite = vi.fn(() => true);
    render(
      <AssistantSelectionToolbar
        root={{ current: root.parentElement }}
        onCite={cite}
        onAskInSideChat={side}
      />,
    );
    collect();
    fireEvent(document, new Event("selectionchange"));
    const button = await screen.findByRole("button", { name: "Cite selection in composer" });
    fireEvent.keyDown(document.body, { key: "Tab" });
    expect(document.activeElement).toBe(button);
    fireEvent.keyDown(button, { key: "Tab" });
    const next = screen.getByRole("button", { name: "Ask in side chat" });
    expect(document.activeElement).toBe(next);
    fireEvent.keyDown(next, { key: "ArrowLeft" });
    expect(document.activeElement).toBe(button);
    expect(side).not.toHaveBeenCalled();
    fireEvent.click(next);
    expect(side).toHaveBeenCalledExactlyOnceWith("quoted words");
    expect(cite).not.toHaveBeenCalled();
  } finally {
    if (old) Object.defineProperty(Range.prototype, "getClientRects", old);
    else Reflect.deleteProperty(Range.prototype, "getClientRects");
  }
});

vi.mock("@/shared/shortcuts/bindings", async (original) => ({
  ...(await original<object>()),
  detectShortcutPlatform: () => "macos",
}));
it("requires a live, unchanged excerpt in the same pane to cite by shortcut", async () => {
  const { root, part, collect, end } = pane();
  const bounds = new DOMRect(0, 0, 480, 430);
  const line = new DOMRect(20, 100, 150, 22);
  for (const element of [root, ...root.querySelectorAll("*")])
    element.getBoundingClientRect = () => bounds;
  part.getClientRects = () => [line] as unknown as DOMRectList;
  const original = Object.getOwnPropertyDescriptor(Range.prototype, "getClientRects");
  Object.defineProperty(Range.prototype, "getClientRects", {
    configurable: true,
    value: () => [line],
  });
  const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
  const cite = vi.fn(() => true);
  const shortcut = (extra: KeyboardEventInit = {}) =>
    fireEvent.keyDown(document.body, {
      code: "KeyJ",
      key: "J",
      metaKey: true,
      altKey: true,
      shiftKey: true,
      ...extra,
    });
  window.addEventListener("keydown", dispatch, true);
  try {
    render(<AssistantSelectionToolbar root={{ current: root.parentElement }} onCite={cite} />);
    collect();
    fireEvent(document, new Event("selectionchange"));
    await screen.findByRole("button", { name: "Cite selection in composer" });
    shortcut({ repeat: true });
    shortcut({ isComposing: true });
    root.dataset.tabKept = "";
    shortcut();
    delete root.dataset.tabKept;
    collect(end, end);
    shortcut();
    expect(cite).not.toHaveBeenCalled();
    collect();
    expect(shortcut()).toBe(false);
    expect(cite).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        messageId: "m1",
        segment: "part1",
        selector: expect.objectContaining({ text: "quoted words" }),
      }),
    );
    expect(document.getSelection()?.rangeCount).toBe(0);
  } finally {
    window.removeEventListener("keydown", dispatch, true);
    if (original) Object.defineProperty(Range.prototype, "getClientRects", original);
    else Reflect.deleteProperty(Range.prototype, "getClientRects");
  }
});
