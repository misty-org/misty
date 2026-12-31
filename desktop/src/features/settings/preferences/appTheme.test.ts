import { afterEach, describe, expect, it, vi } from "vitest";
import { appThemeChangedEvent, appThemeSnapshot, applyAppTheme } from "./appTheme";
import { useAppThemeStore } from "./useAppThemeStore";

describe("app theme", () => {
  afterEach(() => {
    applyAppTheme("dark");
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("starts dark and leaves every color to @misty-ui/desktop's theme", () => {
    expect(appThemeSnapshot().mode).toBe("dark");
    applyAppTheme("dark");
    const root = document.documentElement;
    expect(root.dataset.theme).toBe("dark");
    expect(root.classList.contains("dark")).toBe(true);
    expect(useAppThemeStore.getState().resolvedTheme).toBe("dark");

    applyAppTheme("light");
    expect(root.dataset.theme).toBe("light");
    expect(root.style.colorScheme).toBe("light");
    expect(useAppThemeStore.getState().resolvedTheme).toBe("light");
    expect(root.style.getPropertyValue("--misty-theme-bg")).toBe("");
  });

  it("switches to the light palette and tells native chrome once", () => {
    const changed = vi.fn();
    window.addEventListener(appThemeChangedEvent, changed);
    applyAppTheme("light");
    applyAppTheme("light");
    window.removeEventListener(appThemeChangedEvent, changed);
    expect(appThemeSnapshot().mode).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.classList.contains("dark")).toBe(false);
    expect(changed).toHaveBeenCalledTimes(1);
  });

  it("follows the system appearance when asked", () => {
    vi.stubGlobal(
      "matchMedia",
      vi.fn(() => ({ matches: true }) as MediaQueryList),
    );
    expect(applyAppTheme("system").mode).toBe("light");
  });
});
