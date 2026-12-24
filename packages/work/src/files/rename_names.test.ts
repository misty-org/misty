import { describe, expect, it } from "vitest";
import { renamePreview, ruleFrom, type Renamed } from "./rename_names";
import { noSteps, stepsOf, type StepsForm } from "./rename_steps";

const item = (name: string, more: Partial<Renamed> = {}): Renamed => ({
  path: `/a/${name}`,
  name,
  folder: false,
  modifiedAt: new Date(2024, 4, 1).getTime(),
  ...more,
});
const steps = (form: Partial<StepsForm>) => ({
  kind: "steps" as const,
  steps: stepsOf({ ...noSteps, ...form }),
  typed: [],
});
const none = () => undefined;
const names = (items: Renamed[], form: Partial<StepsForm>) =>
  renamePreview(items, steps(form), [], none).map(({ to }) => to);

describe("renamePreview", () => {
  it("finds text with or without its capitals, and patterns can move parts", () => {
    expect(names([item("IMG_4.jpg")], { find: "img", replace: "Trip $1" })).toEqual([
      "Trip $1_4.jpg",
    ]);
    expect(names([item("IMG_4.jpg")], { find: "img", matchCase: true })).toEqual(["IMG_4.jpg"]);
    expect(names([item("a.b.txt")], { find: ".", replace: "-" })).toEqual(["a-b.txt"]);
    expect(
      names([item("12-May.txt")], { find: "(\\d+)-(\\w+)", replace: "${2} ${1}", pattern: true }),
    ).toEqual(["May 12.txt"]);
  });

  it("changes letters and keeps the extension", () => {
    const one = [item("my BIG trip-to rome.JPG")];
    expect(names(one, { letters: "title" })).toEqual(["My Big Trip-To Rome.JPG"]);
    expect(names(one, { letters: "sentence" })).toEqual(["My big trip-to rome.JPG"]);
  });

  it("puts text, dates and numbers where they are asked to go", () => {
    const form = { prefix: "a", suffix: "z", date: "modified", numbered: true } as const;
    expect(names([item("m.txt")], { ...form, start: "5", step: "10", digits: "3" })).toEqual([
      "2024-05-01 amz 005.txt",
    ]);
  });

  it("marks a name that is taken or that two items would get", () => {
    const rule = { kind: "format", base: "Trip ", start: 1, at: "after" } as const;
    const seen = renamePreview([item("a.jpg"), item("b.jpg")], rule, ["trip 2.jpg"], none);
    expect(seen.map(({ clash }) => clash)).toEqual([false, true]);
    const same = renamePreview(
      [item("a1"), item("a2")],
      steps({ find: "\\d", pattern: true }),
      [],
      none,
    );
    expect(same.every(({ clash }) => clash)).toBe(true);
  });

  it("goes on counting in the next part of a list", () => {
    const rule = { kind: "format", base: "Trip ", start: 4, at: "after" } as const;
    expect(ruleFrom(rule, 10, new Set())).toMatchObject({ start: 14 });
    const numbered = ruleFrom(steps({ numbered: true, step: "2" }), 3, new Set());
    expect(numbered).toMatchObject({ steps: { number: { start: 7 } } });
  });
});
