import { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { terminalFeedback } from "./terminal_feedback";

const notify = vi.hoisted(() => vi.fn());
vi.mock("@misty/ui", () => ({ notify }));
afterEach(() => {
  vi.restoreAllMocks();
  notify.mockReset();
});

it.each(["local", "paired"] as const)(
  "accepts only bounded tagged OSC 9 text from a live %s viewer",
  async (source) => {
    const term = new Terminal({ allowProposedApi: true });
    const write = (data: string) => new Promise<void>((done) => term.write(data, done));
    let active = false;
    const viewer = terminalFeedback(term, () => active, source);
    const dismiss = vi.fn();
    notify.mockImplementation(() => ({ dismiss }));
    let time = 0;
    vi.spyOn(performance, "now").mockImplementation(() => time);
    try {
      await write("\x1b]9;Misty;replay\x07");
      active = true;
      await write("\x1b]9;4;1;75\x07\x1b]9;Misty;\u202e\x07");
      await write("\x1b]9;Misty;" + "a".repeat(1025) + "\x07");
      await write("\x1b]9;Mis");
      expect(notify).not.toHaveBeenCalled();
      await write("ty;agent done:\u202e你好\x1b\\");
      const first = notify.mock.calls[0]![0];
      const label = source === "paired" ? "Paired terminal" : "Local terminal";
      expect(first.message).toBe(label + " — agent done: 你好");
      expect(first.action).toBeUndefined();
      await write("\x1b]9;Misty;duplicate\x07");
      expect(notify).toHaveBeenCalledOnce();
      time += 2000;
      await write("\x1b]9;Misty;" + "🐈".repeat(270) + "\x07");
      expect(notify.mock.calls[1]![0].message).toBe(label + " — " + "🐈".repeat(220));
      expect(dismiss).toHaveBeenCalledOnce();
      first.onDismiss();
      active = false;
      viewer.dismiss();
      expect(dismiss).toHaveBeenCalledTimes(2);
      viewer.dispose();
      active = true;
      time += 2000;
      await write("\x1b]9;Misty;late\x07");
      expect(notify).toHaveBeenCalledTimes(2);
    } finally {
      term.dispose();
    }
  },
);
