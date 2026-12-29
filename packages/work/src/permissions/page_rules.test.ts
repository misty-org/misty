import { describe, expect, it } from "vitest";
import { defaultRules, givesMore, openRules, rulesOf, stricter, withPlace } from "./page_rules";
import { permissionsSignPayload } from "./permissions_api";

describe("page rules", () => {
  it("lets the strictest rule win", () => {
    expect(stricter("yes", "ask")).toBe("ask");
    expect(stricter("ask", "no", "yes")).toBe("no");
    expect(stricter(undefined, undefined)).toBe("yes");
  });

  it("starts a Space with reading allowed and everything else asking", () => {
    for (const page of ["social", "tasks", "library", "work"] as const) {
      const rules = defaultRules[page];
      expect(rules.read).toBe("yes");
      expect(rules.share_outside).toBe("ask");
      expect(new Set(Object.values(rules.change))).toEqual(new Set(["ask"]));
    }
  });

  it("fills in what a document leaves out, and ignores what it can't read", () => {
    const rules = rulesOf("tasks", { read: "maybe", change: { edit: "no", other: "yes" } });
    expect(rules.read).toBe("yes");
    expect(rules.change).toEqual({ create: "ask", edit: "no", organize: "ask" });
  });

  it("drops a place that says nothing more than its page", () => {
    const strict = withPlace(defaultRules.tasks, "team:a", { read: "no" });
    expect(strict.places).toEqual({ "team:a": { read: "no" } });
    expect(withPlace(strict, "team:a", { read: "yes" }).places).toEqual({});
  });

  it("asks for the owner's fingerprint only when agents may do more", () => {
    const before = openRules("tasks");
    const after = { ...before, share_outside: "no" as const };
    expect(givesMore(before, after)).toBe(false);
    expect(givesMore(after, before)).toBe(true);
    const limited = { ...before, changes_per_hour: 10 };
    expect(givesMore(before, limited)).toBe(false);
    expect(givesMore(limited, before)).toBe(true);
    const placed = withPlace(before, "team:a", { change: "no" });
    expect(givesMore(placed, before)).toBe(true);
  });

  it("signs the same text whatever order the fields come in", () => {
    const rules = openRules("calendar");
    const turned = Object.fromEntries(Object.entries(rules).reverse()) as typeof rules;
    expect(permissionsSignPayload("calendar", 2, turned)).toBe(
      permissionsSignPayload("calendar", 2, rules),
    );
  });
});
