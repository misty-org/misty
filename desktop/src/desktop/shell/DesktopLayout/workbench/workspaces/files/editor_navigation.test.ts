import { expect, it } from "vitest";
import { EditorNavigationHistory, locationOf } from "./editor_navigation";

it("coalesces nearby cursor moves, preserves explicit jumps, and drops future locations after a new jump", () => {
  const history = new EditorNavigationHistory();
  const at = (line: number, column = 1) => locationOf({ relative: "index.ts", line, column });
  history.record(at(1));
  history.record(at(8, 4));
  expect(history.step("back")).toBeUndefined();
  history.record(at(9, 2), true);
  history.record(at(18));
  expect(history.step("back")).toEqual(at(9, 2));
  expect(history.step("back")).toEqual(at(8, 4));
  expect(history.step("forward")).toEqual(at(9, 2));
  history.record(locationOf({ relative: "other.ts" }));
  expect(history.step("forward")).toBeUndefined();
  expect(history.step("back")).toEqual(at(9, 2));
});

it("limits history to sixty prior locations per mounted editor", () => {
  const first = new EditorNavigationHistory();
  const second = new EditorNavigationHistory();
  for (let line = 1; line <= 100; line++)
    first.record(locationOf({ relative: "text", line }), true);
  for (let line = 99; line >= 40; line--) expect(first.step("back")?.line).toBe(line);
  expect(first.step("back")).toBeUndefined();
  expect(second.step("forward")).toBeUndefined();
});

it("updates a clamped destination without losing forward history or accepting stale files", () => {
  const history = new EditorNavigationHistory();
  const older = locationOf({ relative: "shrank.ts", line: 500, column: 80 });
  const current = locationOf({ relative: "open.ts", line: 9 });
  const valid = locationOf({ relative: "shrank.ts", line: 20, column: 3 });
  history.record(older);
  history.record(current);
  expect(history.step("back")).toEqual(older);
  history.restored(valid);
  history.restored(current);
  expect(history.current).toEqual(valid);
  expect(history.step("forward")).toEqual(current);
  expect(history.step("back")).toEqual(valid);
});
