/**
 * A command line as the separate words a program is started with. Quotes hold words together. Nothing here is ever run
 * by a shell, so a sign that only a shell knows is refused instead of being passed on as a word.
 */
export function commandWords(line: string): string[] {
  const words: string[] = [];
  let word = "";
  let started = false;
  let quote = "";
  for (let at = 0; at < line.length; at += 1) {
    const ch = line[at]!;
    if (quote) {
      if (ch === quote) quote = "";
      else if (ch === "\\" && quote === '"' && /["\\]/.test(line[at + 1] ?? "")) word += line[++at];
      else word += ch;
    } else if (ch === "'" || ch === '"') {
      quote = ch;
      started = true;
    } else if (/\s/.test(ch)) {
      if (started) words.push(word);
      word = "";
      started = false;
    } else if (/[|&;<>`$]/.test(ch)) {
      throw new Error("Write one command, without |, &, ;, <, >, $ or `");
    } else {
      if (ch === "\\" && at + 1 < line.length) word += line[++at];
      else word += ch;
      started = true;
    }
  }
  if (quote) throw new Error("A quote in the command isn’t closed");
  if (started) words.push(word);
  return words;
}
