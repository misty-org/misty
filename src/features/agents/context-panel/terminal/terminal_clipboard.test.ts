import type { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { terminalClipboard } from "./terminal_clipboard";

const notify = vi.hoisted(() => vi.fn());
vi.mock("@misty/ui", () => ({ notify }));
afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetAllMocks();
});
it.each(["paired", "local"] as const)(
  "offers valid %s selections for review, ignores clipboard reads and expires on detach",
  async (source) => {
    const readText = vi.fn();
    const writeText = vi.fn();
    vi.stubGlobal("navigator", { clipboard: { readText, writeText } });
    let receive!: (payload: string) => boolean;
    let active = true;
    const dispose = vi.fn();
    const term = {
      parser: {
        registerOscHandler(id: number, handler: typeof receive) {
          expect(id).toBe(52);
          receive = handler;
          return { dispose };
        },
      },
    };
    const dismiss = vi.fn();
    notify.mockReturnValue({ dismiss });
    const viewer = terminalClipboard(term as unknown as Terminal, () => active, source);
    for (const body of [
      "c;?",
      "c;",
      "p;aGk=",
      "c;!!",
      "c;/w==",
      "c;AA==",
      "c;" + "A".repeat(90000),
    ]) {
      expect(receive(body)).toBe(true);
    }
    expect(notify).not.toHaveBeenCalled();
    const text = "你好\nMisty";
    const payload = "c;" + btoa(String.fromCharCode(...new TextEncoder().encode(text)));
    receive(payload);
    expect(notify.mock.calls[0]![0].message).toContain(source);
    expect(readText).not.toHaveBeenCalled();
    expect(writeText).not.toHaveBeenCalled();
    expect(JSON.stringify(notify.mock.calls[0])).not.toContain("你好");
    await notify.mock.calls[0]![0].action.onSelect();
    expect(writeText).toHaveBeenCalledExactlyOnceWith(text);
    receive(payload);
    active = false;
    await notify.mock.calls[1]![0].action.onSelect();
    viewer.dispose();
    active = true;
    await notify.mock.calls[1]![0].action.onSelect();
    expect(writeText).toHaveBeenCalledTimes(1);
    expect(dismiss).toHaveBeenCalledOnce();
    expect(dispose).toHaveBeenCalledOnce();
  },
);
