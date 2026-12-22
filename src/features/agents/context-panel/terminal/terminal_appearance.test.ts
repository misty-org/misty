import type { Terminal } from "@xterm/xterm";
import { afterEach, expect, it, vi } from "vitest";
import { terminalTheme } from "@/shared/lib/terminal/appearance";
import { terminalAppearance } from "./terminal_appearance";

const root = document.documentElement;
afterEach(() => {
  root.removeAttribute("style");
  root.removeAttribute("data-theme");
});

it("follows Misty colors with an explicit terminal theme taking precedence", () => {
  root.dataset.theme = "dark";
  root.style.setProperty("--misty-theme-bg", "#0f0f11");
  root.style.setProperty("--misty-theme-active", "#3a3a40");
  root.style.setProperty("--misty-theme-text", "#e6e6e9");
  root.style.setProperty("--tone-group-blue", "#8ab4f8");
  expect(terminalTheme("terminal")).toMatchObject({
    background: "#0f0f11",
    foreground: "#e6e6e9",
    selectionBackground: "#3a3a40",
    blue: "#8ab4f8",
  });
  root.dataset.theme = "light";
  root.style.setProperty("--misty-theme-bg", "#fbfbfc");
  root.style.setProperty("--misty-theme-text", "#26262a");
  root.style.setProperty("--tone-group-blue", "#1a73e8");
  root.style.setProperty("--misty-terminal-blue", "#DEF123");
  expect(terminalTheme("terminal")).toMatchObject({
    background: "#fbfbfc",
    foreground: "#26262a",
    blue: "#DEF123",
  });
});

function harness(active = () => true) {
  const handlers = new Map<string, (params: number[]) => boolean>();
  const term = {
    options: { theme: { background: "#0f0f11" } },
    parser: {
      registerCsiHandler: (
        { prefix, final }: { prefix: string; final: string },
        callback: (params: number[]) => boolean,
      ) => {
        expect(prefix).toBe("?");
        handlers.set(final, callback);
        return { dispose: () => handlers.delete(final) };
      },
    },
  };
  const send = vi.fn();
  const tracker = terminalAppearance(term as unknown as Terminal, send, active);
  const csi = (final: string, ...params: number[]) => handlers.get(final)?.(params);
  const change = (color: string) => {
    term.options.theme.background = color;
    tracker.changed();
  };
  return { tracker, send, csi, change };
}

it("coalesces only subscribed reports until the current viewer is visible", () => {
  let active = false;
  const { tracker, send, csi, change } = harness(() => active);
  csi("n", 996);
  active = true;
  tracker.refresh();
  expect(send).not.toHaveBeenCalled();
  active = false;
  csi("h", 2031);
  csi("n", 996);
  change("#fff");
  change("#000");
  change("#fff");
  tracker.refresh();
  expect(send).not.toHaveBeenCalled();
  active = true;
  tracker.refresh();
  tracker.refresh();
  expect(send).toHaveBeenCalledExactlyOnceWith("\x1b[?997;2n");
  tracker.reset();
  change("#000");
  expect(send).toHaveBeenCalledOnce();
  tracker.dispose();
});

it("responds only to Herdr's theme query, and reports changes only while subscribed", () => {
  const { tracker, send, csi, change } = harness();
  expect(csi("n", 6)).toBe(false);
  expect(csi("h", 1049)).toBe(false);
  expect(csi("n", 996)).toBe(true);
  expect(send).toHaveBeenLastCalledWith("\x1b[?997;1n");
  change("#fff");
  expect(send).toHaveBeenCalledTimes(1);
  expect(csi("h", 2031)).toBe(true);
  expect(csi("n", 996)).toBe(true);
  expect(send).toHaveBeenLastCalledWith("\x1b[?997;2n");
  change("rgb(255, 255, 255)");
  expect(send).toHaveBeenCalledTimes(2);
  change("rgba(10, 12, 14, 1)");
  expect(send).toHaveBeenLastCalledWith("\x1b[?997;1n");
  expect(csi("l", 2031)).toBe(true);
  change("#fff");
  expect(send).toHaveBeenCalledTimes(3);
  tracker.dispose();
  expect(csi("n", 996)).toBeUndefined();
});
