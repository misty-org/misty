import { expect, it } from "vitest";
import { personPortrait, personPortraits } from "./person_portrait";

it("keeps the full server slot range distinct, including zero", () => {
  const urls = Array.from({ length: 64 }, (_, i) => personPortrait("person", i));
  expect(urls.every(Boolean)).toBe(true);
  expect(new Set(urls).size).toBe(64);
  expect(personPortrait("a", 0)).toBe(personPortraits[0]);
  expect(personPortrait("a", 63)).toBe(personPortraits[63]);
  expect(personPortrait("a", 1)).toBe(personPortrait("b", 1));
});

it("falls back deterministically for global accounts and older servers", () => {
  expect(personPortrait("")).toBeNull();
  for (const slot of [undefined, null, 1.5, 64, -1]) {
    expect(personPortrait("a", slot)).toBe(personPortrait("a"));
  }
});
