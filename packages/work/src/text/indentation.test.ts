import { expect, it } from "vitest";
import { indentationOf } from "./indentation";

const of = (text: string, name = "a.ts") => indentationOf(text.split("\n"), name);

it("goes on as the file does", () => {
  expect(of("func a() {\n\treturn\n}", "a.txt")).toBe("\t");
  expect(of("a {\n    b {\n        c\n    }\n}")).toBe("    ");
  expect(of("a {\n  b {\n    c\n  }\n}", "a.py")).toBe("  ");
});

it("doesn't count lines that are only lined up", () => {
  expect(of("/**\n * a\n * b\n */\nif (a) {\n  b\n}")).toBe("  ");
});

it("starts an empty file as its language does", () => {
  expect(of("", "src/main.go")).toBe("\t");
  expect(of("", "Makefile")).toBe("\t");
  expect(of("", "main.rs")).toBe("    ");
  expect(of("", "a.tsx")).toBe("  ");
});
