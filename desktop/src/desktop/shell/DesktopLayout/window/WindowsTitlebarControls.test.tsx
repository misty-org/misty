import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { createRef } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";

vi.mock("./useNativeMaximizeButton", () => ({ useNativeMaximizeButton: () => false }));

const { WindowsTitlebarControls } = await import("./WindowsTitlebarControls");

function show(
  extra: { slot?: HTMLElement | null; maximized?: boolean; systemGlyphs?: boolean } = {},
) {
  const props = {
    minimize: vi.fn(),
    close: vi.fn(),
    toggle: vi.fn(async () => undefined),
    snapSoon: vi.fn(),
    snapCancel: vi.fn(),
  };
  render(
    <TooltipProvider>
      <WindowsTitlebarControls
        systemGlyphs={extra.systemGlyphs ?? false}
        slot={extra.slot ?? null}
        controlsRef={createRef()}
        scale={1}
        isWindowMaximized={extra.maximized ?? false}
        minimizeTitlebarWindow={props.minimize}
        closeTitlebarWindow={props.close}
        toggleTitlebarMaximize={props.toggle}
        showSnapLayoutsSoon={props.snapSoon}
        cancelSnapLayouts={props.snapCancel}
      />
    </TooltipProvider>,
  );
  return props;
}

afterEach(cleanup);

describe("Windows' title bar buttons", () => {
  it("minimizes, maximizes and closes the window", async () => {
    const props = show();
    fireEvent.click(screen.getByRole("button", { name: "Minimize window" }));
    expect(props.minimize).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Maximize window" }));
    await act(async () => undefined);
    expect(props.snapCancel).toHaveBeenCalled();
    expect(props.toggle).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close window" }));
    expect(props.close).toHaveBeenCalled();
  });

  it("offers snap layouts while the pointer rests on maximize", () => {
    const props = show();
    const maximize = screen.getByRole("button", { name: "Maximize window" });
    fireEvent.pointerEnter(maximize);
    expect(props.snapSoon).toHaveBeenCalled();
    fireEvent.pointerLeave(maximize);
    expect(props.snapCancel).toHaveBeenCalled();
  });

  it("restores a maximized window and draws Windows' own glyphs when asked", () => {
    show({ maximized: true, systemGlyphs: true });
    const restore = screen.getByRole("button", { name: "Restore window" });
    expect(restore.textContent).toBe("");
  });

  it("sits in the caption slot it is given", () => {
    const slot = document.createElement("div");
    document.body.append(slot);
    show({ slot });
    expect(slot.querySelector('[aria-label="Close window"]')).not.toBeNull();
    slot.remove();
  });
});
