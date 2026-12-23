import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const env = vi.hoisted(() => ({
  desktop: true,
  status: {
    enabled: false,
    url: null as string | null,
    reachable: true,
    error: null as string | null,
  },
  opened: [] as string[],
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => env.desktop }));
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
import { ProxyStatus } from "./ServerStatusItems";

function show() {
  return render(
    <TooltipProvider>
      <ProxyStatus />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  resetProxyStatusForTests();
  env.desktop = true;
  env.opened.length = 0;
  env.status = { enabled: false, url: null, reachable: true, error: null };
});

afterEach(cleanup);

describe("ProxyStatus", () => {
  it("stays hidden when disabled or not running on desktop", async () => {
    const { container } = show();
    expect(container.textContent).toBe("");

    cleanup();
    resetProxyStatusForTests();
    env.desktop = false;
    env.status = {
      enabled: true,
      url: "http://127.0.0.1:7890",
      reachable: false,
      error: "connection refused",
    };
    const web = show();
    expect(web.container.textContent).toBe("");
  });

  it("shows unreachable proxy with failed mark and opens network settings on click", async () => {
    env.status = {
      enabled: true,
      url: "http://127.0.0.1:7890",
      reachable: false,
      error: "Can't reach proxy at http://127.0.0.1:7890 (connection refused).",
    };
    show();
    const button = await screen.findByRole("button", {
      name: /Proxy unreachable \(127\.0\.0\.1:7890\)/,
    });
    expect(button.querySelector('[data-state="failed"]')).toBeTruthy();
    fireEvent.click(button);
    expect(env.opened).toEqual(["network"]);
  });

  it("shows reachable proxy with online mark", async () => {
    env.status = {
      enabled: true,
      url: "http://127.0.0.1:7890",
      reachable: true,
      error: null,
    };
    show();
    const button = await screen.findByRole("button", { name: /Proxy \(127\.0\.0\.1:7890\)/ });
    expect(button.querySelector('[data-state="online"]')).toBeTruthy();
  });
});
