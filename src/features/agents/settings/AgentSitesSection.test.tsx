import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport } from "@misty/ui";

const mocks = vi.hoisted(() => ({ settings: vi.fn(), update: vi.fn() }));

vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { settings: mocks.settings, updateAgentSites: mocks.update },
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: (props: { label: string; children: React.ReactNode }) => (
    <section aria-label={props.label}>{props.children}</section>
  ),
}));

import { AgentSitesSection } from "./AgentSitesSection";

const ui = () =>
  render(
    <>
      <AgentSitesSection>
        <p>Payments row</p>
      </AgentSitesSection>
      <NoticeViewport />
    </>,
  );

beforeEach(() => {
  mocks.settings.mockReset().mockResolvedValue({
    settings: { agent_block_sensitive: true, agent_blocked_sites: ["casino.test"] },
  });
  mocks.update
    .mockReset()
    .mockImplementation(
      async (change: { block_sensitive?: boolean; blocked_sites?: string[] }) => ({
        settings: {
          agent_block_sensitive: change.block_sensitive ?? true,
          agent_blocked_sites: change.blocked_sites ?? ["casino.test"],
        },
      }),
    );
});
afterEach(cleanup);

describe("AgentSitesSection", () => {
  it("keeps sensitive sites off limits until turned off", async () => {
    ui();
    expect(screen.getByText("Payments row")).toBeTruthy();
    const toggle = screen.getByRole("switch");
    await waitFor(() => expect((toggle as HTMLButtonElement).disabled).toBe(false));
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(screen.getByRole("switch").getAttribute("aria-checked")).toBe("false"),
    );
    expect(mocks.update).toHaveBeenCalledWith({ block_sensitive: false });
  });

  it("saves the other blocked sites, one per line or comma", async () => {
    ui();
    await waitFor(() =>
      expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(false),
    );
    const field = screen.getByRole("textbox") as HTMLTextAreaElement;
    expect(field.value).toBe("casino.test");
    fireEvent.change(field, { target: { value: " casino.test,\nbets.test\n\n" } });
    fireEvent.blur(field);
    await waitFor(() =>
      expect(mocks.update).toHaveBeenCalledWith({ blocked_sites: ["casino.test", "bets.test"] }),
    );
    await waitFor(() =>
      expect((screen.getByRole("textbox") as HTMLTextAreaElement).value).toBe(
        "casino.test\nbets.test",
      ),
    );
  });

  it("says when a change couldn't be saved", async () => {
    mocks.update.mockRejectedValue(new Error("offline"));
    ui();
    await waitFor(() =>
      expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(false),
    );
    fireEvent.click(screen.getByRole("switch"));
    expect(await screen.findByText("Site access could not be saved. Try again.")).toBeTruthy();
  });

  it("says when the settings couldn't load and leaves the controls off", async () => {
    mocks.settings.mockRejectedValue(new Error("offline"));
    ui();
    expect(await screen.findByText("These settings couldn’t load.")).toBeTruthy();
    expect((screen.getByRole("switch") as HTMLButtonElement).disabled).toBe(true);
  });
});
