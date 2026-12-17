import { fireEvent, render, screen, cleanup, waitFor } from "@testing-library/react";
import { useState } from "react";
import { afterEach, expect, it, vi } from "vitest";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import { applyComposerListKey } from "./composer_list_keys";

afterEach(cleanup);
function Editor({ initial, send }: { initial: string; send: () => void }) {
  const [text, setText] = useState(initial);
  return (
    <MistyComposer
      value={text}
      onChange={setText}
      onSubmit={send}
      onKeyDown={(event) => applyComposerListKey(event, text, setText)}
    />
  );
}

it("continues and renumbers on Shift+Enter, restores the caret and still sends on Enter", async () => {
  const send = vi.fn();
  render(<Editor initial={"1. Plan\n2. Finish"} send={send} />);
  const input = screen.getByLabelText("Message") as HTMLTextAreaElement;
  input.focus();
  input.setSelectionRange(7, 7);
  fireEvent.keyDown(input, { key: "Enter", shiftKey: true });
  expect(input.value).toBe("1. Plan\n2. \n3. Finish");
  await waitFor(() => expect(input.selectionStart).toBe(11));
  expect(send).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Enter" });
  expect(send).toHaveBeenCalledOnce();
});

it("nests and lifts selected list items without stealing plain typing or IME keys", async () => {
  const send = vi.fn();
  render(<Editor initial={"- Parent\n- Item"} send={send} />);
  const input = screen.getByLabelText("Message") as HTMLTextAreaElement;
  input.focus();
  input.setSelectionRange(input.value.length, input.value.length);
  fireEvent.keyDown(input, { key: "Tab", isComposing: true });
  expect(input.value).toBe("- Parent\n- Item");
  fireEvent.keyDown(input, { key: "Tab" });
  expect(input.value).toBe("- Parent\n  - Item");
  await waitFor(() => expect(input.selectionStart).toBe(input.value.length));
  fireEvent.keyDown(input, { key: "Tab", shiftKey: true });
  expect(input.value).toBe("- Parent\n- Item");
  fireEvent.change(input, { target: { value: "A paragraph" } });
  expect(fireEvent.keyDown(input, { key: "Tab" })).toBe(true);
  expect(fireEvent.keyDown(input, { key: "Enter", shiftKey: true })).toBe(true);
  expect(send).not.toHaveBeenCalled();
});
