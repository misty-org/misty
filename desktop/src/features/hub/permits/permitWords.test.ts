import { expect, test } from "vitest";
import { amountText, centsOf, noPart, partInShort } from "./permitWords";

test("an amount is read as people write it, and nothing else is taken for one", () => {
  expect(centsOf("25")).toBe(2500);
  expect(centsOf("$9.50")).toBe(950);
  expect(centsOf("9,5")).toBe(950);
  expect(centsOf(" ")).toBeNull();
  for (const wrong of ["many", "1.2.3", "1,000", "99999999"])
    expect(centsOf(wrong)).toBeUndefined();
  expect(amountText(2500)).toBe("25");
  expect(amountText(950)).toBe("9.50");
  expect(amountText(null)).toBe("");
});

test("a negative amount isn't taken for a positive one", () => {
  expect(centsOf("-25")).toBeUndefined();
});

test("an exception says what it holds", () => {
  expect(partInShort(noPart, "USD")).toBe("As every other agent, so far.");
  const said = partInShort(
    { ...noPart, reach: { websites: "ask", screen: "no" }, alone: "no", monthCents: 2000 },
    "USD",
  );
  expect(said).toContain("Asks first: Websites.");
  expect(said).toContain("Never: This computer's screen.");
  expect(said).toContain("Only looks in work you didn't start.");
  expect(said).toContain("in 30 days.");
});
