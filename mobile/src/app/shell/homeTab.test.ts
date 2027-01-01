import { beforeEach, expect, it, vi } from "vitest";

vi.mock("@/state/kept", () => ({
  keptOnPhone: () => ({ getItem: () => null, setItem: () => undefined, removeItem: () => undefined }),
}));

import { openStart, openTab, useHomeTab } from "./homeTab";

const tab = () => useHomeTab.getState().tab;
const merge = (kept: unknown) => useHomeTab.persist.getOptions().merge?.(kept, useHomeTab.getInitialState());

beforeEach(() => useHomeTab.setState({ tab: "build", start: "build" }));

it("opens on Build until the person chooses another page", () => {
  openTab("profile");
  openStart();
  expect(tab()).toBe("build");
  useHomeTab.setState({ start: "social" });
  openStart();
  expect(tab()).toBe("social");
});

it("opens on Build when the page an older Misty kept has no tab anymore", () => {
  expect(merge({ start: "library", left: { home: "tasks" } })).toMatchObject({ tab: "build", start: "build" });
  expect(merge({ start: "social" })).toMatchObject({ tab: "social", start: "social" });
});
