// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { addForwardedPort, removeForwardedPort } from "./ssh_hosts";
import { RemotePortsSummary } from "./RemotePortsSummary";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({
  invoke: (...args: unknown[]) => mocks.invoke(...args),
}));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
}));

describe("RemotePortsSummary", () => {
  const scope = "remote-ports-summary-test";
  const createdIds: string[] = [];

  beforeEach(() => {
    mocks.invoke.mockReset();
  });

  afterEach(() => {
    cleanup();
    for (const id of createdIds.splice(0)) {
      removeForwardedPort(scope, id);
    }
  });

  it("starts and stops a managed SSH port forward live", async () => {
    const rule = addForwardedPort(scope, {
      hostId: "ssh:buildbox",
      target: "dev@buildbox",
      localPort: 8080,
      remotePort: 3000,
    });
    createdIds.push(rule.id);

    mocks.invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "host_remotes_status") {
        return [
          {
            name: "buildbox",
            target: "dev@buildbox",
            local: false,
            online: true,
            session: "default",
            forward_agent: false,
            terminals: 1,
            running: 0,
            waiting: 0,
            bootstrap_command: "",
          },
        ];
      }
      if (cmd === "host_remote_forward_list") return [];
      if (cmd === "host_remote_forward_start") {
        return {
          id: rule.id,
          target: rule.target,
          localPort: rule.localPort,
          remotePort: rule.remotePort,
          pid: 9999,
        };
      }
      if (cmd === "host_remote_forward_stop") return true;
      return undefined;
    });

    render(<RemotePortsSummary scope={scope} />);
    await waitFor(() => expect(screen.getByText("buildbox")).toBeTruthy());

    const startBtn = screen.getByRole("button", { name: "Start port forward" });
    fireEvent.click(startBtn);

    await waitFor(() => expect(screen.getByText("Active")).toBeTruthy());
    expect(mocks.invoke).toHaveBeenCalledWith("host_remote_forward_start", {
      id: rule.id,
      target: "dev@buildbox",
      localPort: 8080,
      remotePort: 3000,
    });

    const stopBtn = screen.getByRole("button", { name: "Stop port forward" });
    fireEvent.click(stopBtn);

    await waitFor(() => expect(screen.queryByText("Active")).toBeNull());
    expect(mocks.invoke).toHaveBeenCalledWith("host_remote_forward_stop", { id: rule.id });
  });
});
