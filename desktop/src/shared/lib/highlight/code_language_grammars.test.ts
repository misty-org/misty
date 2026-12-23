import { describe, expect, it } from "vitest";
import { codeGrammar, codeLanguage, codeLanguageIds } from "./code_languages";
import { tokenize } from "./shiki_highlighter";

describe("the grammars behind code blocks", () => {
  it("loads a real grammar for every language it offers", async () => {
    for (const id of codeLanguageIds) {
      const loaded = (await (codeGrammar(id) as () => Promise<{ default: unknown }>)()).default;
      expect(Array.isArray(loaded) ? loaded.length : loaded, id).toBeTruthy();
    }
  }, 60_000);

  it("reads every short name as a language it has a grammar for", () => {
    for (const name of ["sh", "py", "rb", "rs", "kt", "yml", "md", "objc", "tf", "console"])
      expect(codeLanguageIds).toContain(codeLanguage(name));
  });

  it("colors a line of code with the loaded grammar", async () => {
    const lines = await tokenize("const a = 1;\nlet b = 'x';", "typescript");
    expect(lines).toHaveLength(2);
    expect(lines[0]!.map((token) => token.content).join("")).toBe("const a = 1;");
    const again = await tokenize("fn main() {}", "rust");
    expect(again[0]!.map((token) => token.content).join("")).toBe("fn main() {}");
  });
});
