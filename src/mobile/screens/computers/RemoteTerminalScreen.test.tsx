import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TerminalStreamEvent } from "@/features/account";

const mocks = vi.hoisted(() => ({
  hostAttachTerminal: vi.fn(),
  hostTerminalInput: vi.fn(),
  hostTerminalClose: vi.fn(),
}));

vi.mock("@/features/account", () => ({
  hostAttachTerminal: mocks.hostAttachTerminal,
  hostTerminalInput: mocks.hostTerminalInput,
  hostTerminalClose: mocks.hostTerminalClose,
}));

const { RemoteTerminalScreen } = await import("./RemoteTerminalScreen");

beforeEach(() => {
  vi.clearAllMocks();
  mocks.hostTerminalInput.mockResolvedValue({ written: 4 });
  mocks.hostTerminalClose.mockResolvedValue({ ok: true });
});

afterEach(() => {
  cleanup();
});

describe("RemoteTerminalScreen", () => {
  it("streams terminal output and sends commands", async () => {
    const emitter: { send?: (event: TerminalStreamEvent) => void } = {};
    const close = vi.fn();
    mocks.hostAttachTerminal.mockImplementation(
      async (
        _hostId: string,
        _termId: string,
        handlers: { onData: (ev: TerminalStreamEvent) => void },
      ) => {
        emitter.send = handlers.onData;
        return { initial: { id: "t1", seq: 0 }, streamId: "str_1", close };
      },
    );

    render(
      <FormFactorProvider value="touch">
        <TooltipProvider shortcutHints={false}>
          <StackNavigator
            label="Devices"
            initialRoutes={[
              {
                key: "term",
                title: "Shell",
                render: () => <RemoteTerminalScreen hostId="mac-1" terminalId="t1" title="Shell" />,
              },
            ]}
          />
        </TooltipProvider>
      </FormFactorProvider>,
    );

    await waitFor(() =>
      expect(mocks.hostAttachTerminal).toHaveBeenCalledWith("mac-1", "t1", expect.any(Object)),
    );
    emitter.send?.({
      event: "snapshot",
      id: "t1",
      terminal_seq: 1,
      data: btoa("hello from host\n"),
    });
    await waitFor(() => expect(screen.getByText(/hello from host/)).toBeTruthy());

    const input = screen.getByLabelText("Terminal command");
    fireEvent.change(input, { target: { value: "ls" } });
    fireEvent.click(screen.getByLabelText("Run command"));
    await waitFor(() =>
      expect(mocks.hostTerminalInput).toHaveBeenCalledWith("mac-1", "t1", "ls\n"),
    );
  });
});
