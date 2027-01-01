import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider, resetNotices } from "@misty-ui/desktop";

const native = vi.hoisted(() => ({
  proxy: { enabled: false, url: null as string | null },
  fail: {} as Record<string, string>,
  sets: [] as Array<Record<string, unknown>>,
}));

vi.mock("@api/native/invoke", () => ({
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
import { PROXY_CHANGED_EVENT, resetProxyStatusForTests } from "./useProxyStatus";
import { clearCachedResources } from "@api/cache/cachedResource";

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
  resetProxyStatusForTests();
  native.proxy = { enabled: false, url: null };
  native.fail = {};
  native.sets.length = 0;
});

afterEach(cleanup);

describe("the engines' proxy", () => {
  it("reveals an empty address input on toggle without auto-saving, and toggling back off does not save", async () => {
    show();
    const toggle = await screen.findByRole("switch", { name: "Use a proxy" });
    fireEvent.click(toggle);
    const field = (await screen.findByRole("textbox", {
      name: "Proxy address",
    })) as HTMLInputElement;
    expect(field.value).toBe("");
    expect(field.placeholder).toBe("http://127.0.0.1:7890");
    expect(native.sets).toHaveLength(0);

    fireEvent.click(toggle);
    expect(screen.queryByRole("textbox", { name: "Proxy address" })).toBeNull();
    expect(native.sets).toHaveLength(0);
  });

  it("saves the proxy only when clicking Save and notifies listeners", async () => {
    const onChanged = vi.fn();
    window.addEventListener(PROXY_CHANGED_EVENT, onChanged);
    try {
      show();
      fireEvent.click(await screen.findByRole("switch", { name: "Use a proxy" }));
      const field = await screen.findByRole("textbox", { name: "Proxy address" });
      fireEvent.change(field, { target: { value: "http://127.0.0.1:7890" } });
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
      await waitFor(() =>
        expect(native.sets).toEqual([{ enabled: true, url: "http://127.0.0.1:7890" }]),
      );
      expect(await screen.findByText("The proxy is on for new requests.")).toBeTruthy();
      expect(onChanged).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener(PROXY_CHANGED_EVENT, onChanged);
    }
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

  it("keeps the draft open with the typed address when Save fails", async () => {
    native.fail.engine_proxy_set =
      "Can't reach proxy at http://127.0.0.1:7890 (connection refused).";
    show();
    const toggle = await screen.findByRole("switch", { name: "Use a proxy" });
    fireEvent.click(toggle);
    const field = (await screen.findByRole("textbox", {
      name: "Proxy address",
    })) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "http://127.0.0.1:7890" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(
      await screen.findByText("Can't reach proxy at http://127.0.0.1:7890 (connection refused)."),
    ).toBeTruthy();
    expect(toggle.getAttribute("aria-checked")).toBe("true");
    expect(field.value).toBe("http://127.0.0.1:7890");
  });

  it("disables an enabled proxy immediately on toggle off, and reverts if disabling fails", async () => {
    native.proxy = { enabled: true, url: "http://127.0.0.1:7890" };
    show();
    const toggle = await screen.findByRole("switch", { name: "Use a proxy" });
    const field = await screen.findByRole("textbox", { name: "Proxy address" });
    fireEvent.change(field, { target: { value: "not-saved-broken" } });
    fireEvent.click(toggle);
    await waitFor(() =>
      expect(native.sets).toEqual([{ enabled: false, url: "http://127.0.0.1:7890" }]),
    );
    expect(await screen.findByText("The proxy is off; new requests go direct.")).toBeTruthy();

    cleanup();
    clearCachedResources();
    resetNotices();
    native.proxy = { enabled: true, url: "http://127.0.0.1:7890" };
    native.fail.engine_proxy_set = "Disk read-only";
    show();
    const toggleAgain = await screen.findByRole("switch", { name: "Use a proxy" });
    fireEvent.click(toggleAgain);
    expect(await screen.findByText("Disk read-only")).toBeTruthy();
    await waitFor(() => expect(toggleAgain.getAttribute("aria-checked")).toBe("true"));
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
