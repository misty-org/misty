import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settleDeviceSettings } from "@/tests/fake_device_settings";
import { useSetupStore } from "@/features/account/setup/use_setup_store";

const db = await vi.hoisted(async () =>
  (await import("@/tests/fake_device_settings")).fakeDeviceSettings(),
);
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: db.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => false }));
async function restart() {
  vi.resetModules();
  const { useSetupStore: fresh } = await import("@/features/account/setup/use_setup_store");
  await settleDeviceSettings();
  return fresh;
}

beforeEach(async () => {
  await settleDeviceSettings();
  useSetupStore.setState({ welcomed: false });
  localStorage.clear();
  db.reset();
  vi.clearAllMocks();
});
afterEach(cleanup);

it("remembers after a restart that setup was finished", async () => {
  useSetupStore.getState().finishWelcome();
  await settleDeviceSettings();
  expect(db.read("first-run-setup")).toEqual({ welcomed: true });
  localStorage.clear();
  expect((await restart()).getState().welcomed).toBe(true);
});
