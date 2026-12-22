import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const env = vi.hoisted(() => ({
  status: {
    enabled: false,
    url: null as string | null,
    reachable: true,
    error: null as string | null,
  },
  opened: [] as string[],
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/features/settings", () => ({
  openSettings: (page: string) => env.opened.push(page),
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string) => {
    if (command === "engine_proxy_status") return env.status;
    return undefined;
  }),
}));

import { resetProxyStatusForTests } from "@/features/engine-config/network/use_proxy_status";
import { LiveStatus } from "./LiveStatus";

beforeEach(() => {
  resetProxyStatusForTests();
  env.opened.length = 0;
  env.status = { enabled: false, url: null, reachable: true, error: null };
});

afterEach(cleanup);

describe("LiveStatus proxy hint", () => {
  it("shows unreachable proxy guidance while retrying and opens Network settings", async () => {
    env.status = {
      enabled: true,
      url: "http://127.0.0.1:7890",
      reachable: false,
      error: "Can't reach proxy at http://127.0.0.1:7890 (connection refused).",
    };
    render(
      <TooltipProvider>
        <LiveStatus phrase="Retrying, attempt 2 of 10 — API error" retrying />
      </TooltipProvider>,
    );
    expect(
      await screen.findByText("Can't reach proxy at http://127.0.0.1:7890 (connection refused)."),
    ).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Network settings" }));
    expect(env.opened).toEqual(["network"]);
  });

  it("does not show proxy hint when not retrying", () => {
    env.status = {
      enabled: true,
      url: "http://127.0.0.1:7890",
      reachable: false,
      error: "Can't reach proxy at http://127.0.0.1:7890 (connection refused).",
    };
    render(
      <TooltipProvider>
        <LiveStatus phrase="Thinking" />
      </TooltipProvider>,
    );
    expect(screen.queryByRole("button", { name: "Network settings" })).toBeNull();
  });
});
