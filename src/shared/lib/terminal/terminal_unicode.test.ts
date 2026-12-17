import { expect, it } from "vitest";
import { loadXterm } from "./xterm_loader";
import { activateTerminalUnicodeProvider } from "./terminal_unicode";

it("uses the same terminal columns for wide text, joined emoji and ASCII before replay", async () => {
  const { Terminal, enableUnicode } = await loadXterm();
  const term = new Terminal({ cols: 40, rows: 5, allowProposedApi: true });
  try {
    enableUnicode(term);
    activateTerminalUnicodeProvider(term);
    expect(term.unicode.activeVersion).toBe("misty-11-zwj");
    await new Promise<void>((done) => term.write("║猫👩‍💻!║", done));
    const row = term.buffer.active.getLine(0)!;
    expect(row.getCell(1)?.getWidth()).toBe(2);
    expect(row.getCell(3)?.getChars()).toBe("👩‍💻");
    expect(row.getCell(5)?.getChars()).toBe("!");
    expect(term.buffer.active.cursorX).toBe(7);
  } finally {
    term.dispose();
  }
});

it("falls back to the registered width table if the xterm internals change", async () => {
  const { Terminal, enableUnicode } = await loadXterm();
  const term = new Terminal({ allowProposedApi: true });
  try {
    enableUnicode(term);
    term.unicode.activeVersion = "6";
    activateTerminalUnicodeProvider({ unicode: term.unicode });
    expect(term.unicode.activeVersion).toBe("11");
  } finally {
    term.dispose();
  }
});
