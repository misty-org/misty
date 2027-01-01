import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { NoticeViewport, resetNotices } from "@misty-ui/desktop";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  settings: vi.fn(),
  updateAppActionsAsk: vi.fn(),
}));

vi.mock("@features/agents/runs/invocations/api", () => ({ aiSurfaceAPI: api }));

import { AppActionsAskSection } from "./AppActionsAskSection";

describe("AppActionsAskSection", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    api.settings.mockResolvedValue({ settings: { app_actions_ask: true } });
  });

  afterEach(() => {
    cleanup();
    act(() => resetNotices());
  });

  it("loads the saved choice and saves a change through the server", async () => {
    api.updateAppActionsAsk.mockResolvedValue({ settings: { app_actions_ask: false } });
    render(<AppActionsAskSection />);

    const toggle = await screen.findByRole("switch", { name: "Ask before connected app actions" });
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("true"));
    fireEvent.click(toggle);

    expect(api.updateAppActionsAsk).toHaveBeenCalledWith(false);
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("false"));
  });

  it("shows a plain notice when saving fails", async () => {
    api.updateAppActionsAsk.mockRejectedValue(new Error("pq: raw server failure"));
    render(
      <>
        <NoticeViewport />
        <AppActionsAskSection />
      </>,
    );

    const toggle = await screen.findByRole("switch", { name: "Ask before connected app actions" });
    await waitFor(() => expect(toggle.hasAttribute("disabled")).toBe(false));
    fireEvent.click(toggle);

    const notice = await screen.findByRole("alert");
    expect(notice.textContent).toBe("This setting couldn’t be saved. Try again.");
    expect(toggle.getAttribute("aria-checked")).toBe("true");
  });
});
