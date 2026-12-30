import { useRef } from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { usePaintedChatRows, VIRTUALIZE_ROW_THRESHOLD } from "./use_painted_chat_rows";

afterEach(cleanup);

function Chat({ count }: { count: number }) {
  const containerRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const rows = Array.from({ length: count }, (_, index) => ({
    key: `row-${index}`,
    turnKey: `turn-${index}`,
    turnIndex: index,
    messageId: `message-${index}`,
    kind: "answer" as const,
    pinned: false,
    estimatedHeight: 100,
  }));
  const latest = useRef(rows);
  if (latest.current.length !== count) latest.current = rows;
  usePaintedChatRows({
    conversationId: "chat",
    rows: latest.current,
    viewModeKey: "default",
    suspendVirtualization: false,
    containerRef,
    listRef,
  });
  return (
    <div data-testid="scroller" style={{ overflowY: "auto" }}>
      <div ref={containerRef}>
        <div ref={listRef} />
      </div>
    </div>
  );
}

it("turns off the browser's scroll correction only while it corrects the place itself", () => {
  const { rerender } = render(<Chat count={VIRTUALIZE_ROW_THRESHOLD + 1} />);
  const anchor = () => screen.getByTestId("scroller").style.getPropertyValue("overflow-anchor");
  expect(anchor()).toBe("none");
  rerender(<Chat count={VIRTUALIZE_ROW_THRESHOLD} />);
  expect(anchor()).toBe("");
});
