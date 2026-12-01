import { afterEach, describe, expect, it, vi } from "vitest";
import { readTheme, themeSource } from "./theme_source";

const root = document.documentElement;

afterEach(() => {
  root.removeAttribute("style");
  delete root.dataset.themeMode;
});

describe("readTheme", () => {
  it("hands apps Misty's colors and fonts", () => {
    root.style.setProperty("--misty-theme-bg", " #111 ");
    root.style.setProperty("--hairline", "1px");
    root.style.setProperty("--font-sans", "Inter");
    root.dataset.themeMode = "light";
    expect(readTheme()).toEqual({
      mode: "light",
      tokens: { "--misty-theme-bg": "#111", "--hairline": "1px" },
      fonts: { sans: "Inter", mono: "ui-monospace, Menlo, monospace" },
    });
  });

  it("is dark with the default fonts when nothing is set", () => {
    expect(readTheme()).toEqual({
      mode: "dark",
      tokens: {},
      fonts: { sans: "Inter, system-ui, sans-serif", mono: "ui-monospace, Menlo, monospace" },
    });
  });
});

describe("themeSource", () => {
  it("tells apps when the theme changes until they stop listening", async () => {
    expect(themeSource.get().mode).toBe("dark");
    const listener = vi.fn();
    const stop = themeSource.subscribe(listener);
    root.dataset.themeMode = "light";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(listener).toHaveBeenLastCalledWith(expect.objectContaining({ mode: "light" }));
    stop();
    listener.mockClear();
    root.dataset.themeMode = "dark";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(listener).not.toHaveBeenCalled();
  });
});
