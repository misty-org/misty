import { expect, test } from "vitest";
import { afterKey, tapped } from "./held_keys";

test("a modifier is held for one key, then kept, then let go", () => {
  const once = tapped({}, "ctrl");
  expect(once).toEqual({ ctrl: "once" });
  const kept = tapped(once, "ctrl");
  expect(kept).toEqual({ ctrl: "kept" });
  expect(tapped(kept, "ctrl")).toEqual({});
});

test("a key lets go of what was held for it alone", () => {
  expect(afterKey({ shift: "kept", meta: "once" })).toEqual({ shift: "kept" });
});
