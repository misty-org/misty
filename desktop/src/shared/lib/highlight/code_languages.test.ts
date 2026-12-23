import { describe, expect, it } from "vitest";
import { codeGrammar, codeLanguage, codeLanguageIds } from "./code_languages";

describe("which grammar colors a code block", () => {
  it("reads a fence's language by its name or a common short name", () => {
    expect(codeLanguage("TypeScript")).toBe("typescript");
    expect(codeLanguage("ts")).toBe("typescript");
    expect(codeLanguage("zsh")).toBe("shellscript");
    expect(codeLanguage("c#")).toBe("csharp");
    expect(codeLanguage("Dockerfile")).toBe("docker");
    expect(codeLanguage("yml")).toBe("yaml");
  });

  it("leaves a block it has no grammar for plain", () => {
    expect(codeLanguage("brainfork")).toBeUndefined();
    expect(codeLanguage("")).toBeUndefined();
    expect(codeLanguage(undefined)).toBeUndefined();
    expect(codeLanguage("constructor")).toBeUndefined();
  });

  it("lists every grammar in order, each one loadable", async () => {
    expect([...codeLanguageIds]).toEqual([...codeLanguageIds].sort());
    expect(codeLanguageIds).toContain("rust");
    for (const id of codeLanguageIds) expect(typeof codeGrammar(id)).toBe("function");
    const rust = await (codeGrammar("rust") as () => Promise<{ default: unknown }>)();
    expect(rust.default).toBeTruthy();
  });
});
