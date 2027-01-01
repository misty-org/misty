import { expect, it } from "vitest";
import { asksSecret, linesAfter, linesOf, readAt, rememberRead } from "./terminalReading";

it("gives only what came after an earlier read", () => {
  expect(linesAfter(["$ ls", "a", "$"], ["$ ls", "a", "$"])).toEqual([]);
  expect(linesAfter(["$ ls", "a", "$"], ["$ ls", "a", "$ pwd", "/shop", "$"])).toEqual([
    "$ pwd",
    "/shop",
    "$",
  ]);
  expect(linesAfter(["building"], ["building", "done"])).toEqual(["done"]);
});

it("finds its place when old lines have gone, and says so when the screen was cleared", () => {
  const before = Array.from({ length: 5_000 }, (_, index) => `line ${index}`);
  const now = [...before.slice(3), "new 1", "new 2", "new 3"];
  expect(linesAfter(before, now)).toEqual(["new 1", "new 2", "new 3"]);
  expect(linesAfter(["one", "two", "$"], ["$"])).toBeNull();
});

it("knows a prompt for something secret by its last line", () => {
  for (const line of ["Password:", "[sudo] password for sam: ", "Enter passphrase for key '/k':"])
    expect(asksSecret(linesOf(`$ x\n${line}`)), line).toBe(true);
  for (const line of ["$", "password changed", "Password: then more"])
    expect(asksSecret(linesOf(line)), line).toBe(false);
});

it("keeps a cursor to the terminal it came from", () => {
  const cursor = rememberRead("one", ["a"]);
  expect(readAt("one", cursor)).toEqual(["a"]);
  expect(readAt("two", cursor)).toBeUndefined();
});
