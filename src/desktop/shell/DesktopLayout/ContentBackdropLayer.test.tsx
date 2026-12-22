import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useContentBackdrop } from "@/features/app-windows/settings/content_backdrop_store";
import { ContentBackdropLayer } from "./ContentBackdropLayer";

const webviewMocks = vi.hoisted(() => ({
  setBrowserWebviewsSuspended: vi.fn(),
}));

vi.mock("@/features/app-windows", async () => {
  const store = await vi.importActual<
    typeof import("@/features/app-windows/settings/content_backdrop_store")
  >("@/features/app-windows/settings/content_backdrop_store");
  return {
    ...store,
    hydrateContentBackdrop: vi.fn(async () => undefined),
    setBrowserWebviewsSuspended: webviewMocks.setBrowserWebviewsSuspended,
  };
});

describe("ContentBackdropLayer screensaver", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    webviewMocks.setBrowserWebviewsSuspended.mockClear();
    vi.spyOn(document, "hasFocus").mockReturnValue(true);
    useContentBackdrop.setState({
      url: null,
      kind: null,
      name: null,
      mimeType: null,
      opacity: 0.25,
      idlePauseSeconds: 10,
      hydrated: true,
    });
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("activates the screensaver on window blur even without a video background", () => {
    render(<ContentBackdropLayer side="left" />);
    expect(screen.queryByRole("button", { name: "Click anywhere to enter" })).toBeNull();

    act(() => {
      window.dispatchEvent(new Event("blur"));
      vi.advanceTimersByTime(10_000);
    });

    const overlay = screen.getByRole("button", { name: "Click anywhere to enter" });
    expect(overlay).toBeTruthy();
    expect(webviewMocks.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(
      true,
      "backdrop-screensaver",
    );

    fireEvent.click(overlay);
    act(() => {
      vi.advanceTimersByTime(400);
    });

    expect(screen.queryByRole("button", { name: "Click anywhere to enter" })).toBeNull();
    expect(webviewMocks.setBrowserWebviewsSuspended).toHaveBeenLastCalledWith(
      false,
      "backdrop-screensaver",
    );
  });

  it("does not activate the screensaver when set to Never (0)", () => {
    useContentBackdrop.setState({ idlePauseSeconds: 0 });
    render(<ContentBackdropLayer side="left" />);

    act(() => {
      window.dispatchEvent(new Event("blur"));
      vi.advanceTimersByTime(60_000);
    });

    expect(screen.queryByRole("button", { name: "Click anywhere to enter" })).toBeNull();
  });
});
