import { beforeEach, expect, it, vi } from "vitest";
import { clearCachedResources } from "@/api/cache/cached_resource";
import { refreshCliStatus } from "./clis/use_cli_version_status";
import {
  ENGINE_IDS,
  ENGINE_NAMES,
  OFFERED_ENGINES,
  OFFICIAL_EDITABLE_ENGINES,
} from "./channels/engines";
import { officialGemini, supportedGemini } from "./gemini";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: native.invoke }));

beforeEach(() => {
  clearCachedResources();
  native.invoke.mockReset();
});

it("offers Gemini under its own name with no provider config editor", () => {
  expect(ENGINE_IDS).toContain("gemini");
  expect(OFFERED_ENGINES).toContain("gemini");
  expect(ENGINE_NAMES.gemini).toBe("Gemini CLI");
  expect(OFFICIAL_EDITABLE_ENGINES).not.toContain("gemini");
});

it.each(["0.68.0", "v0.68.1", "1.0.0"])("accepts compatible version %s", (version) => {
  expect(supportedGemini(version)).toBe(true);
});
it.each([
  "0.67.99",
  "Gemini CLI 0.69.0",
  "0.68.0+build.3",
  "1.2.3-preview",
  "1.0.0; run",
  "1.0.4294967296",
  "0.68.0-preview.1",
  "",
  null,
  undefined,
  "0.68",
  "not a version 2.0.0",
])("rejects unknown or outdated version %s", (version) => {
  expect(supportedGemini(version)).toBe(false);
});

it("requires a single active, official configuration", () => {
  const row = { engine: "gemini", enabled: true, channels: [], current: null };
  expect(officialGemini([row])).toBe(true);
  expect(officialGemini([{ ...row, current: "__local_settings_json__" }])).toBe(true);
  expect(officialGemini([{ ...row, enabled: false }])).toBe(false);
  expect(officialGemini([{ ...row, current: "override" }])).toBe(false);
  expect(officialGemini([{ ...row, channels: [{}] }])).toBe(false);
  expect(officialGemini([row, row])).toBe(false);
  expect(officialGemini([])).toBe(false);
});

it("checks just the local binary version without starting an authentication probe", async () => {
  native.invoke.mockResolvedValue({ engine: "gemini", installed: true, localVersion: "0.68.0" });
  await refreshCliStatus("gemini");
  expect(native.invoke).toHaveBeenCalledExactlyOnceWith("engine_cli_status", { engine: "gemini" });
});
