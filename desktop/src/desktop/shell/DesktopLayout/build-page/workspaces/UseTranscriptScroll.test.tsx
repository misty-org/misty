import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useTranscriptScroll } from "./use_transcript_scroll";

function Chat({ messages = ["ask", "reply"], working = true }) {
  const { transcriptRef, showEarlier } = useTranscriptScroll({
    shown: true,
    conversationId: "chat",
    conversation: { messages: messages.map((id) => ({ id })) },
    working,
    hasOlder: false,
    loadOlder: async () => {},
  });
  return (
    <div ref={transcriptRef} onScroll={showEarlier} role="log">
      <button aria-expanded={false}>Read checkout.ts</button>
      <p>Hello</p>
    </div>
  );
}

let height: number;
beforeEach(() => {
  height = 1200;
  vi.useFakeTimers();
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(() => height);
  const positions = new WeakMap<HTMLElement, number>();
  vi.spyOn(HTMLElement.prototype, "scrollTop", "get").mockImplementation(function (
    this: HTMLElement,
  ) {
    return Math.min(positions.get(this) ?? 0, height - 400);
  });
  vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(function (
    this: HTMLElement,
    value: number,
  ) {
    positions.set(this, Math.max(0, Math.min(height - 400, value)));
  });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

async function nextFrame() {
  await Promise.resolve();
  act(() => {
    vi.advanceTimersToNextFrame();
  });
}

let written = 0;
async function resize(log: HTMLElement, by: number) {
  height += by;
  log.querySelector("p")!.firstChild!.nodeValue = `Hello ${(written += 1)}`;
  await nextFrame();
}

async function scrollUp(log: HTMLElement, to: number) {
  fireEvent.wheel(log, { deltaY: -40 });
  log.scrollTop = to;
  fireEvent.scroll(log);
  await nextFrame();
}

async function open() {
  const view = render(<Chat />);
  await nextFrame();
  return { view, log: view.getByRole("log") };
}

it("keeps up with the reply while the agent works", async () => {
  const { log } = await open();
  expect(log.scrollTop).toBe(800);
  await resize(log, 100);
  expect(log.scrollTop).toBe(900);
  // A step that folds away makes the chat shorter for a moment.
  await resize(log, -60);
  await resize(log, 200);
  expect(log.scrollTop).toBe(1040);
});

it("stays where the reader scrolled up, even when the turn ends, until they return", async () => {
  const { view, log } = await open();
  await scrollUp(log, 500);
  await resize(log, 100);
  view.rerender(<Chat working={false} />);
  await nextFrame();
  expect(log.scrollTop).toBe(500);
  log.scrollTop = 900;
  fireEvent.scroll(log);
  await nextFrame();
  await resize(log, 100);
  expect(log.scrollTop).toBe(1000);
});

it("shows the newest message when one is sent", async () => {
  const { view, log } = await open();
  await scrollUp(log, 500);
  height += 100;
  view.rerender(<Chat messages={["ask", "reply", "again"]} />);
  expect(log.scrollTop).toBe(900);
});

it("keeps the reader's place when earlier messages load above it", async () => {
  const { view, log } = await open();
  await scrollUp(log, 100);
  height += 3000;
  view.rerender(<Chat messages={["older", "ask", "reply"]} />);
  await nextFrame();
  expect(log.scrollTop).toBe(3100);
  await resize(log, 100);
  expect(log.scrollTop).toBe(3100);
});

it("leaves an opened step in view", async () => {
  const { view, log } = await open();
  fireEvent.click(view.getByRole("button"));
  await resize(log, 300);
  expect(log.scrollTop).toBe(800);
  act(() => {
    vi.advanceTimersByTime(500);
  });
  await resize(log, 100);
  expect(log.scrollTop).toBe(800);
});

it("goes on following after a step is closed", async () => {
  const { view, log } = await open();
  fireEvent.click(view.getByRole("button"));
  await resize(log, -100);
  act(() => {
    vi.advanceTimersByTime(500);
  });
  await resize(log, 200);
  expect(log.scrollTop).toBe(900);
});
