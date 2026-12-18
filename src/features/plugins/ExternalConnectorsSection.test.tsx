import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  confirmAction: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: mocks.confirmAction }));

import { ExternalConnectorsSection } from "./ExternalConnectorsSection";

describe("ExternalConnectorsSection", () => {
  beforeEach(() => {
    mocks.invoke.mockReset();
    mocks.invoke.mockResolvedValue({
      provider: "telegram",
      connected: true,
      mode: "byo",
      protection: "os-keyring",
    });
    mocks.confirmAction.mockReset();
    localStorage.clear();
  });

  afterEach(() => {
    cleanup();
  });

  it("replaces Coming soon with live OAuth, BYO token, iMessage, and Twilio connectors", async () => {
    render(<ExternalConnectorsSection />);

    expect(screen.queryByText(/coming soon/i)).toBeNull();
    expect(screen.getByText("Slack")).toBeTruthy();
    expect(screen.getByText("Discord")).toBeTruthy();
    expect(screen.getByText("Lark")).toBeTruthy();
    expect(screen.getByText("Google Workspace")).toBeTruthy();
    expect(screen.getByText("Telegram")).toBeTruthy();
    expect(screen.getByText("WhatsApp")).toBeTruthy();
    expect(screen.getByText("Microsoft Teams")).toBeTruthy();
    expect(screen.getByText("macOS iMessage bridge")).toBeTruthy();
    expect(screen.getByText("Twilio / VoIP phone (BYO)")).toBeTruthy();

    // Save Telegram BYO token to OS keyring and clear input
    const tgInput = screen.getByLabelText("Telegram bot token") as HTMLInputElement;
    fireEvent.change(tgInput, { target: { value: "123456:telegram-secret" } });
    fireEvent.click(screen.getAllByRole("button", { name: "Save token" })[0]!);

    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("ext_oauth_provider_set_token", {
        provider: "telegram",
        accessToken: "123456:telegram-secret",
        refreshToken: null,
      }),
    );
    expect(tgInput.value).toBe("");
  });

  it("enforces opt-in and draft-and-confirm before sending iMessage drafts", async () => {
    render(<ExternalConnectorsSection />);

    // Opt in to macOS iMessage bridge
    fireEvent.click(screen.getByRole("switch", { name: "Enable macOS iMessage bridge" }));

    const recipient = screen.getByLabelText("iMessage recipient");
    const draft = screen.getByLabelText("iMessage draft");
    fireEvent.change(recipient, { target: { value: "+15551234567" } });
    fireEvent.change(draft, { target: { value: "Deploy ready" } });

    // Cancel confirmation -> must not call ext_imessage_send_draft
    mocks.confirmAction.mockResolvedValueOnce(false);
    fireEvent.click(screen.getByRole("button", { name: "Review and send" }));
    await waitFor(() => expect(mocks.confirmAction).toHaveBeenCalledTimes(1));
    expect(mocks.invoke).not.toHaveBeenCalledWith("ext_imessage_send_draft", expect.anything());

    // Approve confirmation -> calls ext_imessage_send_draft with confirmed: true
    mocks.confirmAction.mockResolvedValueOnce(true);
    fireEvent.click(screen.getByRole("button", { name: "Review and send" }));
    await waitFor(() =>
      expect(mocks.invoke).toHaveBeenCalledWith("ext_imessage_send_draft", {
        recipient: "+15551234567",
        body: "Deploy ready",
        confirmed: true,
      }),
    );
  });
});
