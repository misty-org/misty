import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider, resetNotices } from "@misty/ui";

const native = vi.hoisted(() => ({
  proxy: { enabled: false, url: null as string | null },
  fail: {} as Record<string, string>,
  sets: [] as Array<Record<string, unknown>>,
}));

vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    if (native.fail[command]) throw new Error(native.fail[command]);
    if (command === "engine_proxy_get") return native.proxy;
    if (command === "engine_proxy_set") {
      native.sets.push(args);
      native.proxy = { enabled: args.enabled as boolean, url: args.url as string | null };
      return native.proxy;
    }
    return undefined;
  }),
}));

import { NetworkSection } from "./NetworkSection";
import { clearCachedResources } from "@/api/cache/cached_resource";

function show() {
  return render(
    <TooltipProvider>
      <NetworkSection />
      <NoticeViewport />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  clearCachedResources();
  resetNotices();
  native.proxy = { enabled: false, url: null };
  native.fail = {};
  native.sets.length = 0;
});

afterEach(cleanup);

describe("the engines' proxy", () => {
  it("turns the proxy on at the usual address and says it applies to engines started from now", async () => {
    show();
    fireEvent.click(await screen.findByRole("switch", { name: "Use a proxy" }));
    await waitFor(() =>
      expect(native.sets).toEqual([{ enabled: true, url: "http://127.0.0.1:7890" }]),
    );
    expect(await screen.findByText("The proxy is on for engines started from now.")).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Proxy address" }) as HTMLInputElement).value).toBe(
      "http://127.0.0.1:7890",
    );
  });

  it("saves a new address only once it changed", async () => {
    native.proxy = { enabled: true, url: "http://proxy:1" };
    show();
    const field = await screen.findByRole("textbox", { name: "Proxy address" });
    const save = screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    fireEvent.change(field, { target: { value: "socks5://proxy:2" } });
    fireEvent.click(save);
    await waitFor(() => expect(native.sets).toEqual([{ enabled: true, url: "socks5://proxy:2" }]));
    expect(await screen.findByText("Proxy saved.")).toBeTruthy();
  });

  it("won't keep the proxy on without an address", async () => {
    native.proxy = { enabled: true, url: "http://proxy:1" };
    show();
    const field = await screen.findByRole("textbox", { name: "Proxy address" });
    fireEvent.change(field, { target: { value: "  " } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("Enter a proxy address to turn the proxy on.")).toBeTruthy();
    expect(native.sets).toHaveLength(0);
  });

  it("puts the switch back when saving fails", async () => {
    native.fail.engine_proxy_set = "Not a proxy address";
    show();
    const toggle = await screen.findByRole("switch", { name: "Use a proxy" });
    fireEvent.click(toggle);
    expect(await screen.findByText("Not a proxy address")).toBeTruthy();
    await waitFor(() => expect(toggle.getAttribute("aria-checked")).toBe("false"));
  });

  it("says when the proxy couldn't be read, and tries again", async () => {
    native.fail.engine_proxy_get = "No settings file";
    show();
    expect(await screen.findByText("No settings file")).toBeTruthy();
    delete native.fail.engine_proxy_get;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("switch", { name: "Use a proxy" })).toBeTruthy();
  });
});
