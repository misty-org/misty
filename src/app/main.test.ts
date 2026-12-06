import { beforeEach, afterEach, describe, expect, it, vi } from "vitest";
const loads = vi.hoisted(() => ({ host: vi.fn() }));
vi.mock("./HostMain", () => {
  loads.host();
  return { startup: Promise.resolve() };
});
beforeEach(() => {
  vi.resetModules();
  vi.clearAllMocks();
  Object.defineProperty(window, "__TAURI_INTERNALS__", { configurable: true, value: {} });
  document.body.innerHTML = '<div id="root"></div>';
});
afterEach(() => {
  history.replaceState(null, "", "/");
  Reflect.deleteProperty(window, "__TAURI_INTERNALS__");
  document.body.removeAttribute("style");
  document.body.innerHTML = "";
});
describe("desktop renderer isolation during updates", () => {
  it("boots the ordinary host window normally", async () => {
    history.replaceState(null, "", "/agents");
    await (
      await import("./main")
    ).startup;
    expect(loads.host).toHaveBeenCalledOnce();
  });
});
