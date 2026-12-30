import { defaultRules, type PermissionDocument } from "@misty/work/permissions/page_rules";
import { expect, it } from "vitest";
import { findPlaceRule, placeRuleSummary } from "./place_rules";

const makeDoc = (page: PermissionDocument["page"], overrides: Partial<PermissionDocument> = {}): PermissionDocument => ({
  page,
  space_id: "sp_1",
  version: "1.0.abc",
  revision: 1,
  can_edit: true,
  rules: defaultRules[page],
  updated_by: "u_1",
  updated_at: "2026-12-27T00:00:00Z",
  shared: "Open channels",
  own: "",
  never: "Direct messages and private channels",
  places: [],
  text: "",
  ...overrides,
});

it("finds direct open places and omits private places not listed by the server", () => {
  const social = makeDoc("social", {
    places: [{ kind: "channel", id: "ch_open", name: "#general", remember: true, can_change: true }],
  });
  const matched = findPlaceRule([social], "channel", "ch_open");
  expect(matched?.place.id).toBe("ch_open");
  expect(matched?.inherited).toBe(false);
  expect(findPlaceRule([social], "channel", "ch_private")).toBeUndefined();
});

it("falls back to a page's open notebook when the page inherits its switch", () => {
  const library = makeDoc("library", {
    places: [{ kind: "page", id: "nb_1", name: "Handbook", remember: false, can_change: true }],
  });
  const matched = findPlaceRule([library], "page", "pg_child", "nb_1");
  expect(matched?.place.id).toBe("nb_1");
  expect(matched?.inherited).toBe(true);
  expect(placeRuleSummary(matched!.document, matched!.place)).toBe("Not remembered");
});

it("summarizes stricter, unremembered, and default place rules clearly", () => {
  const place = { kind: "team" as const, id: "team_1", name: "Core", remember: true, can_change: true };
  const plainDoc = makeDoc("tasks", { places: [place] });
  expect(placeRuleSummary(plainDoc, place)).toBe("As the page");

  const strictDoc = makeDoc("tasks", {
    places: [place],
    rules: { ...defaultRules.tasks, places: { "team:team_1": { change: "no" } } },
  });
  expect(placeRuleSummary(strictDoc, place)).toBe("Stricter");
});
