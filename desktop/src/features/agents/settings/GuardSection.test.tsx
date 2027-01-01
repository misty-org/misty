// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const mocks = vi.hoisted(() => ({ list: vi.fn(), set: vi.fn() }));

vi.mock("@api/native/guard", () => ({ guardRulesList: mocks.list, guardRuleSet: mocks.set }));
vi.mock("@shared/platform/tauri", () => import("@/tests/mocks/tauriHost"));

import { clearCachedResources } from "@api/cache/cachedResource";
import { GuardSection } from "./GuardSection";

const rules = (reset: boolean) => [
  { id: "work/git-reset-hard", label: "Reset the project", on: reset, offInNah: false },
  { id: "work/stash-drop", label: "Drop a stash", on: true, offInNah: true },
  { id: "secrets/env-read", label: "Read secrets", on: false, offInNah: false },
];

beforeEach(() => {
  mocks.list.mockReset().mockResolvedValue(rules(true));
  mocks.set.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  clearCachedResources();
});

const openWork = async (count: string) =>
  fireEvent.click(await screen.findByRole("button", { name: `Your work · ${count} on` }));

test("a switch turns a rule off, and the page shows what is saved", async () => {
  render(<GuardSection />);
  await openWork("1 of 2");
  mocks.list.mockResolvedValue(rules(false));
  fireEvent.click(screen.getByRole("switch", { name: "Reset the project" }));
  await waitFor(() => expect(mocks.set).toHaveBeenCalledWith("work/git-reset-hard", false));
  await screen.findByRole("button", { name: "Your work · 0 of 2 on" });
});

test("a rule that is off in the person's own nah shows off and can't be switched here", async () => {
  render(<GuardSection />);
  await openWork("1 of 2");
  const drop = screen.getByRole("switch", { name: "Drop a stash" });
  expect(drop).toHaveProperty("disabled", true);
  expect(drop.getAttribute("aria-checked")).toBe("false");
});

test("a rule stays on when the person isn't confirmed", async () => {
  mocks.set.mockRejectedValue(new Error("Not confirmed"));
  render(<GuardSection />);
  await openWork("1 of 2");
  const reset = screen.getByRole("switch", { name: "Reset the project" });
  fireEvent.click(reset);
  await waitFor(() => expect(mocks.set).toHaveBeenCalled());
  await waitFor(() => expect(reset).toHaveProperty("disabled", false));
  expect(reset.getAttribute("aria-checked")).toBe("true");
});
