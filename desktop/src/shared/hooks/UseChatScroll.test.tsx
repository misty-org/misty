import { act, cleanup, fireEvent, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ComposerDock } from "@misty-ui/desktop";
import { readChatScroll } from "./chatScrollMemory";
import { useChatScroll } from "./useChatScroll";

function Chat({ channel, visible = true }: { channel: string; visible?: boolean }) {
  const { scrollRef, onScroll } = useChatScroll({ memoryKey: channel, ready: true, size: 1 });
  return visible ? (
    <div ref={scrollRef} onScroll={onScroll} role="log">
      <div data-message-id="reply">Hello</div>
    </div>
  ) : null;
}

let height: number;
let messageTop: number;
beforeEach(() => {
  height = 1200;
  messageTop = 0;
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
    return positions.get(this) ?? 0;
  });
  vi.spyOn(HTMLElement.prototype, "scrollTop", "set").mockImplementation(function (
    this: HTMLElement,
    value: number,
  ) {
    positions.set(this, Math.max(0, Math.min(height - 400, value)));
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    const top = this.dataset.messageId ? messageTop - this.parentElement!.scrollTop : 0;
    return new DOMRect(0, top, 300, height);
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

it("follows streamed text and appended rows even when the previous scroll event arrives late", async () => {
  const view = render(<Chat channel="agent" visible={false} />);
  view.rerender(<Chat channel="agent" />);
  const log = view.getByRole("log");
  expect(log.scrollTop).toBe(800);
  await nextFrame();
  height += 100;
  log.firstChild!.firstChild!.nodeValue = "Hello there";
  fireEvent.scroll(log);
  await nextFrame();
  expect(log.scrollTop).toBe(900);
  height += 120;
  log.append(document.createElement("div"));
  await nextFrame();
  expect(log.scrollTop).toBe(1020);
});

it("keeps a small upward scroll anchored through growth, prepends and reopening, then resumes at the end", async () => {
  const view = render(<Chat channel="text" />);
  const log = view.getByRole("log");
  fireEvent.wheel(log, { deltaY: -20 });
  log.scrollTop = 780;
  fireEvent.scroll(log);
  height += 200;
  log.firstChild!.textContent = "More";
  await nextFrame();
  expect(log.scrollTop).toBe(780);
  messageTop += 100;
  height += 100;
  log.prepend(document.createElement("div"));
  await nextFrame();
  expect(log.scrollTop).toBe(880);
  view.unmount();
  expect(readChatScroll("text")).toMatchObject({ bottom: false, id: "reply", offset: -780 });
  height += 200;
  const reopened = render(<Chat channel="text" />).getByRole("log");
  expect(reopened.scrollTop).toBe(880);
  reopened.scrollTop = height - 400;
  fireEvent.scroll(reopened);
  height += 100;
  reopened.firstChild!.textContent = "Another reply";
  await nextFrame();
  expect(reopened.scrollTop).toBe(height - 400);
  expect(readChatScroll("text")?.bottom).toBe(true);
});

it("keeps following when tool output collapses and the reply grows before scroll fires", async () => {
  const log = render(<Chat channel="tools" />).getByRole("log");
  await nextFrame();
  height -= 340;
  log.scrollTop = height - 400;
  height += 480;
  log.firstChild!.textContent = "Expanded reply";
  fireEvent.scroll(log);
  await nextFrame();
  expect(log.scrollTop).toBe(height - 400);
  expect(readChatScroll("tools")?.bottom).toBe(true);
});

function StreamingChat() {
  const { scrollRef, onScroll } = useChatScroll({ memoryKey: "jump", ready: true, size: 1 });
  return (
    <section>
      <div ref={scrollRef} className="misty-scrollbar-composer" onScroll={onScroll} role="log">
        <div data-message-id="stream">Answer</div>
      </div>
      <ComposerDock>
        <textarea />
      </ComposerDock>
    </section>
  );
}

it("Jump to latest resumes following before the next chunk or scroll event", async () => {
  const view = render(<StreamingChat />);
  const log = view.getByRole("log");
  fireEvent.wheel(log, { deltaY: -410 });
  log.scrollTop = 390;
  fireEvent.scroll(log);
  await nextFrame();
  fireEvent.click(view.getByText("Jump to latest"));
  height += 500;
  log.firstChild!.textContent = "New chunk";
  fireEvent.scroll(log);
  await nextFrame();
  expect(log.scrollTop).toBe(height - 400);
  expect(readChatScroll("jump")?.bottom).toBe(true);
});

function Anchored({ initialId }: { initialId?: string }) {
  const { scrollRef, onScroll } = useChatScroll({
    memoryKey: "opened-anchor",
    ready: true,
    size: 1,
    initialId,
  });
  return (
    <div ref={scrollRef} onScroll={onScroll} role="log">
      <div data-message-id="prompt">My last prompt</div>
    </div>
  );
}
it("starts at the user's last prompt once and retains a deliberate reading position when reopened", async () => {
  messageTop = 332;
  const view = render(<Anchored initialId="prompt" />);
  const log = view.getByRole("log");
  expect(log.scrollTop).toBe(332);
  fireEvent.wheel(log, { deltaY: -40 });
  log.scrollTop = 292;
  fireEvent.scroll(log);
  await nextFrame();
  view.rerender(<Anchored initialId="other" />);
  expect(log.scrollTop).toBe(292);
  view.unmount();
  const reopened = render(<Anchored initialId="prompt" />);
  expect(reopened.getByRole("log").scrollTop).toBe(292);
});
