import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useHostsStore } from "@/features/account/devices/remote_control";
import type { BotRecord } from "@/features/sessions";
import { BotEditorDialog } from "./BotEditorDialog";

const mocks = vi.hoisted(() => ({
  hostProvidersProbe: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

vi.mock("@/features/account/devices/host_transport", () => ({
  hostProvidersProbe: mocks.hostProvidersProbe,
}));

function makeDevice(overrides: Partial<{ id: string; name: string; online: boolean; remote_control: boolean }>) {
  return {
    id: overrides.id ?? "dev-a",
    name: overrides.name ?? "Dedicated Server A",
    platform: "linux",
    kind: "computer",
    online: overrides.online ?? true,
    remote_control: overrides.remote_control ?? true,
    is_main: false,
    last_seen_at: Date.now(),
  } as unknown as ReturnType<typeof useHostsStore.getState>["devices"][number];
}

describe("BotEditorDialog", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mocks.hostProvidersProbe.mockResolvedValue({ providers: [] });
    useHostsStore.setState({
      devices: [],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("blocks creating a Bot when no enrolled remote computers exist and never offers local", () => {
    const onSave = vi.fn().mockResolvedValue(undefined);
    render(
      <BotEditorDialog
        open
        account="acc_1"
        onSave={onSave}
        onClose={vi.fn()}
      />,
    );

    expect(screen.queryByText(/This computer \(local\)/i)).toBeNull();
    expect(screen.getByTestId("no-remote-computers-notice")).toBeTruthy();
    expect(screen.getByText(/Bots require an enrolled dedicated remote computer/i)).toBeTruthy();
    const createBtn = screen.getByRole("button", { name: /Create Bot/i });
    expect((createBtn as HTMLButtonElement).disabled).toBe(true);
    expect(onSave).not.toHaveBeenCalled();
  });

  it("creates a Bot on an enrolled dedicated remote computer", async () => {
    useHostsStore.setState({
      devices: [makeDevice({ id: "homelab-1", name: "Homelab Mac Mini" })],
      loaded: true,
      load: vi.fn().mockResolvedValue([]),
    });
    const onSave = vi.fn().mockResolvedValue(undefined);
    const onClose = vi.fn();

    render(
      <BotEditorDialog
        open
        account="acc_1"
        onSave={onSave}
        onClose={onClose}
      />,
    );

    expect(screen.queryByText(/This computer \(local\)/i)).toBeNull();
    fireEvent.change(screen.getByPlaceholderText("Researcher"), {
      target: { value: "Nightly Builder" },
    });
    const createBtn = screen.getByRole("button", { name: /Create Bot/i });
    expect((createBtn as HTMLButtonElement).disabled).toBe(false);
    fireEvent.click(createBtn);

    await waitFor(() => {
      expect(onSave).toHaveBeenCalledWith(
        expect.objectContaining({
          name: "Nightly Builder",
          deviceId: "homelab-1",
          deviceName: "Homelab Mac Mini",
          provider: "claude",
        }),
      );
    });
    expect(onClose).toHaveBeenCalled();
  });
});
