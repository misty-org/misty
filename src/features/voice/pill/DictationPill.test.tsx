import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  listener: undefined as ((event: { payload: unknown }) => void) | undefined,
  stopped: vi.fn(),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    listen: async (_name: string, listener: (event: { payload: unknown }) => void) => {
      host.listener = listener;
      return host.stopped;
    },
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(async () => undefined) }));

import { emit } from "@tauri-apps/api/event";
import { DictationPill } from "./DictationPill";

const pill = (state: Record<string, unknown>) =>
  act(() =>
    host.listener?.({
      payload: { phase: "listening", text: "", provisional: "", power: 0, locked: false, ...state },
    }),
  );

const words = () => screen.getAllByRole("status")[0]!.textContent;

afterEach(cleanup);

describe("the dictation pill", () => {
  it("shows it is listening and stops when asked", async () => {
    const { unmount } = render(
      <TooltipProvider>
        <DictationPill />
      </TooltipProvider>,
    );
    expect(words()).toContain("Listening");
    fireEvent.click(screen.getByRole("button", { name: "Mute and stop dictation" }));
    expect(emit).toHaveBeenCalledWith("misty://dictation-pill-stop", {});
    await act(async () => undefined);
    pill({ text: "Hello", provisional: "there", power: 0.2, locked: true });
    expect(words()).toContain("Hello there");
    expect(screen.getByText("Hands-free")).toBeTruthy();
    pill({ phase: "finishing", text: "Hello there" });
    expect(words()).toContain("Hello there");
    expect(screen.getByLabelText("Finishing")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Mute and stop dictation" })).toBeNull();
    expect(screen.queryByText("Hands-free")).toBeNull();
    pill({ phase: "notice", note: "Didn't catch anything." });
    expect(words()).toContain("Didn't catch anything.");
    pill({ provisional: "maybe" });
    expect(words()).toContain("maybe");
    unmount();
    await act(async () => undefined);
    expect(host.stopped).toHaveBeenCalled();
  });
});
