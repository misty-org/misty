import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";

const mocks = vi.hoisted(() => ({
  catalog: vi.fn(),
  check: vi.fn(),
  list: vi.fn(),
  connect: vi.fn(),
  disconnect: vi.fn(),
  open: vi.fn(async () => undefined),
  changed: null as null | ((outcome: { ok: boolean; message?: string }) => void),
}));

vi.mock("./direct_api", () => ({
  directAppsAPI: {
    catalog: mocks.catalog,
    check: mocks.check,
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

const app = (name: string, checked = true) => ({
  name,
  description: `${name} does things`,
  url: `https://${name.toLowerCase()}.test/mcp`,
  app: name.toLowerCase(),
  icon: "",
  checked,
});

const ui = (node: React.ReactNode) =>
  render(
    <TooltipProvider>
      {node}
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  mocks.catalog.mockReset().mockResolvedValue({ apps: [app("Linear"), app("Notion")], total: 2 });
  mocks.check.mockReset().mockResolvedValue({});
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
    ui(<DirectApps query="" />);
    expect(await screen.findByText("Server down")).toBeTruthy();
    expect(screen.queryByRole("searchbox")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("button", { name: "Connect Linear" })).toBeTruthy();
  });
  it("lists apps to connect and sends the person to the app's own sign-in", async () => {
    ui(<DirectApps />);
    fireEvent.click(await screen.findByRole("button", { name: "Connect Linear" }));
    await waitFor(() => expect(mocks.open).toHaveBeenCalledWith("https://linear.test/authorize"));
    expect(mocks.connect).toHaveBeenCalledWith("https://linear.test/mcp", "Linear");
    expect(
      await screen.findByText("Finish signing in to Linear in your browser, then come back here."),
    ).toBeTruthy();
    expect(
      (screen.getByRole("button", { name: "Connect Linear" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    mocks.list.mockResolvedValue([
      { id: "x1", app: "linear", name: "Linear", url: "https://linear.test/mcp", created_at: "" },
    ]);
    await act(async () => mocks.changed?.({ ok: true }));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Connect Linear" })).toBeNull(),
    );
    expect(screen.getByText("Linear does things")).toBeTruthy();
  });

  it("says when a sign-in didn't finish", async () => {
    ui(<DirectApps />);
    await screen.findByRole("button", { name: "Connect Linear" });
    await act(async () => mocks.changed?.({ ok: false, message: "Linear said no." }));
    expect(await screen.findByText("Linear said no.")).toBeTruthy();
  });

  it("says when connecting fails", async () => {
    mocks.connect.mockRejectedValue("nope");
    ui(<DirectApps />);
    fireEvent.click(await screen.findByRole("button", { name: "Connect Notion" }));
    expect(await screen.findByText("Notion couldn’t be connected.")).toBeTruthy();
  });

  it("checks unchecked apps and offers only those that sign in without a key", async () => {
    mocks.catalog.mockResolvedValue({
      apps: [app("Open", false), app("Keyless", false), app("Gone", false)],
      total: 3,
    });
    mocks.check.mockResolvedValue({
      "https://open.test/mcp": "open",
      "https://keyless.test/mcp": "keyless",
    });
    ui(<DirectApps />);
    expect(await screen.findByRole("button", { name: "Connect Keyless" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Connect Open" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Connect Gone" })).toBeNull();
    expect(mocks.check).toHaveBeenCalledWith([
      "https://open.test/mcp",
      "https://keyless.test/mcp",
      "https://gone.test/mcp",
    ]);
  });

  it("disconnects a connected app from its menu", async () => {
    mocks.list.mockResolvedValue([
      { id: "x1", app: "linear", name: "Linear", url: "https://linear.test/mcp", created_at: "" },
    ]);
    ui(<DirectApps />);
    await screen.findByText("Linear does things");
    const row = screen.getByText("Linear does things").closest("li")!;
    fireEvent.contextMenu(row);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Disconnect" }));
    await waitFor(() => expect(mocks.disconnect).toHaveBeenCalledWith("x1"));
    expect(mocks.list).toHaveBeenCalledTimes(2);
  });

  it("folds a long list behind a count and then loads more pages", async () => {
    mocks.catalog.mockImplementation(async (_term: string, offset: number) =>
      offset === 0
        ? { apps: [app("A1"), app("A2"), app("A3")], total: 5 }
        : { apps: [app("A3"), app("A4"), app("A5")], total: 5 },
    );
    ui(<DirectApps limit={2} />);
    await screen.findByRole("button", { name: "Connect A1" });
    expect(screen.queryByRole("button", { name: "Connect A3" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "3 more apps" }));
    expect(await screen.findByRole("button", { name: "Connect A3" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show more" }));
    expect(await screen.findByRole("button", { name: "Connect A5" })).toBeTruthy();
    expect(mocks.catalog).toHaveBeenLastCalledWith("", 3);
    expect(screen.getAllByRole("button", { name: "Connect A3" })).toHaveLength(1);
  });

  it("searches the catalog by what is typed, and says when nothing matches", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      mocks.catalog.mockImplementation(async (term: string) =>
        term ? { apps: [], total: 0 } : { apps: [app("Linear")], total: 1 },
      );
      ui(<DirectApps />);
      await screen.findByRole("button", { name: "Connect Linear" });
      fireEvent.change(screen.getByRole("searchbox", { name: "Find an app" }), {
        target: { value: "zzz" },
      });
      await act(async () => vi.advanceTimersByTimeAsync(400));
      expect(
        await screen.findByText("No app by that name takes a direct sign-in yet."),
      ).toBeTruthy();
      expect(mocks.catalog).toHaveBeenCalledWith("zzz", 0);
    } finally {
      vi.useRealTimers();
    }
  });
});
