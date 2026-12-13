import { act, cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ tauri: false, refresh: vi.fn(async () => undefined) }));

vi.mock("@/features/account", () => ({
  useNativeSessionStore: (select: (state: { refreshSession: () => Promise<void> }) => unknown) =>
    select({ refreshSession: host.refresh }),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));

const { AppPagesLayout } = await import("./AppPagesLayout");

function at(path: string) {
  return render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route element={<AppPagesLayout />}>
          <Route path="*" element={<span>Page</span>} />
        </Route>
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  host.tauri = false;
  host.refresh.mockClear();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the app's own pages", () => {
  it("names the window after the page", () => {
    at("/agents/hub");
    expect(screen.getByRole("main").textContent).toBe("Page");
    expect(document.title).toBe("Misty - Agents");
    cleanup();
    at("/signin");
    expect(document.title).toBe("Misty - Sign in");
    cleanup();
    at("/elsewhere");
    expect(document.title).toBe("Misty");
  });

  it("keeps the session fresh every ten minutes in the desktop app", () => {
    vi.useFakeTimers();
    host.tauri = true;
    at("/spaces");
    act(() => void vi.advanceTimersByTime(10 * 60 * 1000));
    expect(host.refresh).toHaveBeenCalledTimes(1);
  });
});
