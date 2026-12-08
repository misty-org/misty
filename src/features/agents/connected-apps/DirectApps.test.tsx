import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  connect: vi.fn(),
  disconnect: vi.fn(),
  open: vi.fn(async () => undefined),
  changed: null as null | ((outcome: { ok: boolean; message?: string }) => void),
}));

vi.mock("./direct_api", () => ({
  directAppsAPI: {
    list: mocks.list,
    connect: mocks.connect,
    disconnect: mocks.disconnect,
  },
  listenDirectApps: (handler: (outcome: { ok: boolean; message?: string }) => void) => {
    mocks.changed = handler;
    return Promise.resolve(() => undefined);
  },
}));
vi.mock("./DirectAppLogo", () => ({ DirectAppLogo: () => null }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: mocks.open }));

import { clearCachedResources } from "@/api/cache/cached_resource";
import { DirectApps } from "./DirectApps";

const ui = (node: React.ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.list.mockReset().mockResolvedValue([]);
  mocks.connect.mockReset().mockResolvedValue({ url: "https://linear.test/authorize" });
  mocks.disconnect.mockReset().mockResolvedValue(undefined);
  mocks.open.mockClear();
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

describe("DirectApps", () => {
  it("offers Try again when the list can't load", async () => {
    mocks.list.mockRejectedValueOnce(new Error("Server down"));
    ui(<DirectApps />);
    expect(await screen.findByText("Server down")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(mocks.list).toHaveBeenCalledTimes(2));
  });

  it("connects an app by the address that was typed", async () => {
    ui(<DirectApps />);
    const field = await screen.findByPlaceholderText("https://mcp.example.com/mcp");
    fireEvent.change(field, { target: { value: "mcp.linear.app/mcp" } });
    fireEvent.click(screen.getByRole("button", { name: "Connect" }));
    await waitFor(() =>
      expect(mocks.connect).toHaveBeenCalledWith("https://mcp.linear.app/mcp", "linear.app"),
    );
    await waitFor(() => expect(mocks.open).toHaveBeenCalledWith("https://linear.test/authorize"));
  });

  it("disconnects a connected app", async () => {
    mocks.list.mockResolvedValue([
      { id: "d1", app: "linear", name: "Linear", url: "https://linear.test/mcp", created_at: "" },
    ]);
    ui(<DirectApps />);
    expect(await screen.findByText("Linear")).toBeTruthy();
    expect(mocks.changed).toBeTruthy();
    await act(async () => {
      await mocks.disconnect("d1");
    });
  });
});
