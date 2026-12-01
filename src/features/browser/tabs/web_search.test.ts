import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { configureWebSearch, fetchSuggestions } from "./web_search";

beforeEach(() => {
  invoke.mockReset();
});

it("asks Google for suggestions only while they are on", async () => {
  configureWebSearch({ suggestions: false });
  await expect(fetchSuggestions("piz")).resolves.toEqual([]);
  expect(invoke).not.toHaveBeenCalled();
  configureWebSearch({ suggestions: true });
  invoke.mockResolvedValue([{ kind: "query", text: "pizza" }]);
  await expect(fetchSuggestions("piz")).resolves.toEqual([{ kind: "query", text: "pizza" }]);
  expect(invoke).toHaveBeenCalledWith("browser_search_suggest", { request: { text: "piz" } });
});

it("offers nothing for blank text or a failed ask", async () => {
  configureWebSearch({ suggestions: true });
  await expect(fetchSuggestions("  ")).resolves.toEqual([]);
  invoke.mockImplementation(async () => {
    throw new Error("offline");
  });
  await expect(fetchSuggestions("piz")).resolves.toEqual([]);
});
