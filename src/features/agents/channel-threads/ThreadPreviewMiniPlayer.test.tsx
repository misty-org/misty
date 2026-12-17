import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { ThreadPreviewMiniPlayer, usePreviewMiniPlayer } from "./ThreadPreviewMiniPlayer";

describe("ThreadPreviewMiniPlayer", () => {
  afterEach(() => {
    cleanup();
    usePreviewMiniPlayer.getState().dismiss();
  });

  it("renders nothing when dismissed and opens or dismisses when shown", () => {
    const onOpenRoute = vi.fn();
    const { container } = render(<ThreadPreviewMiniPlayer onOpenRoute={onOpenRoute} />);
    expect(container.firstChild).toBeNull();

    act(() => {
      usePreviewMiniPlayer.getState().show({
        threadId: "t-1",
        title: "Refactor auth",
        route: "/home/workbench?workspace=local-1",
        status: "Working",
        previewText: "Running vitest suite",
      });
    });

    expect(screen.getByText("Running vitest suite")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Dismiss preview" }));
    expect(usePreviewMiniPlayer.getState().item).toBeNull();
  });
});
