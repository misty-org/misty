// Latin letters, ligatures and fullwidth ASCII, each with the combining marks after it: the text
// NFKD can fold to ASCII letters. An ASCII letter joins a run only when marks follow it (e +
// U+0301). Why: fullwidth slash and backslash (U+FF0F, U+FF3C) stay unfolded so they never become
// separators.
const LATIN_FOLDABLE_RUN =
  /(?:(?:[\u00a0-\u02ff\u1e00-\u1eff\ufb00-\ufb06\uff01-\uff0e\uff10-\uff3b\uff3d-\uff5e]|[A-Za-z](?=[\u0300-\u036f]))[\u0300-\u036f]*)+/g;
const LATIN_COMBINING_MARKS = /[\u0300-\u036f]+/g;
// Letters NFKD keeps whole, spelled as their languages write them in ASCII.
const UNSPLIT_LATIN_LETTERS: Readonly<Record<string, string>> = {
  ß: "ss",
  ẞ: "SS",
  Æ: "AE",
  æ: "ae",
  Ð: "D",
  ð: "d",
  Đ: "D",
  đ: "d",
  Ħ: "H",
  ħ: "h",
  ı: "i",
  Ł: "L",
  ł: "l",
  Ø: "O",
  ø: "o",
  Œ: "OE",
  œ: "oe",
  Þ: "TH",
  þ: "th",
};
const UNSPLIT_LATIN_LETTER = new RegExp(`[${Object.keys(UNSPLIT_LATIN_LETTERS).join("")}]`, "g");

function foldLatinRun(run: string): string {
  // Why: NFKD reorders a long mixed mark run in quadratic time; stripping marks first keeps it linear.
  return run
    .replace(LATIN_COMBINING_MARKS, "")
    .normalize("NFKD")
    .replace(LATIN_COMBINING_MARKS, "")
    .replace(UNSPLIT_LATIN_LETTER, (letter) => UNSPLIT_LATIN_LETTERS[letter] ?? letter);
}

/** Folds accented Latin letters for an ASCII name (é → e, ß → ss, ﬁ → fi, Ａ → A). Other scripts keep
 *  their letters and the combining marks after them (и + U+0306 stays), so ASCII callers filter after. */
function foldLatinAccents(input: string): string {
  // Why: only Latin runs are normalized, each distinct one once, so a long pasted prompt stays one scan.
  const folded = new Map<string, string>();
  return input.replace(LATIN_FOLDABLE_RUN, (run) => {
    let result = folded.get(run);
    if (result === undefined) {
      result = foldLatinRun(run);
      folded.set(run, result);
    }
    return result;
  });
}

function foldWorkspaceNameWhitespaceToHyphen(input: string): string {
  let result = "";
  let pendingHyphen = false;
  for (let index = 0; index < input.length; index += 1) {
    if (isWorkspaceNameWhitespace(input.charCodeAt(index))) {
      pendingHyphen = true;
      continue;
    }
    if (pendingHyphen) {
      result += "-";
      pendingHyphen = false;
    }
    result += input[index];
  }
  return result;
}

function isWorkspaceNameWhitespace(code: number): boolean {
  return (
    code === 32 ||
    (code >= 9 && code <= 13) ||
    code === 160 ||
    code === 5760 ||
    (code >= 8192 && code <= 8202) ||
    code === 8232 ||
    code === 8233 ||
    code === 8239 ||
    code === 8287 ||
    code === 12288 ||
    code === 65279
  );
}

function normalizeApostrophes(input: string): string {
  return input.replace(/[\u2018\u2019]/g, "'");
}

// Keep contractions/possessives from creating stray t/s words or branch segments.
function removeIntraWordApostrophes(input: string): string {
  return normalizeApostrophes(input).replace(/([\p{L}\p{N}])'(?=[\p{L}\p{N}])/gu, "$1");
}

export function slugifyForWorkspaceName(input: string): string {
  const normalized = removeIntraWordApostrophes(foldLatinAccents(input))
    .trim()
    .toLowerCase()
    .replace(/[\\/]+/g, "-");
  return (
    foldWorkspaceNameWhitespaceToHyphen(normalized)
      .replace(/[^a-z0-9._-]+/g, "-")
      .replace(/-+/g, "-")
      // Match main’s sanitizer: git check-ref-format rejects repeated dots.
      .replace(/\.{2,}/g, ".")
      .replace(/^[.-]+|[.-]+$/g, "")
      .slice(0, 48)
      .replace(/[-._]+$/g, "")
  );
}

/** Names a workspace after the task, issue or pull request it is for, leaving out a key the title repeats. */
export function sourceName(
  { key, title }: { key: string; title: string },
  taken: Iterable<string> = [],
) {
  const head = key.trim();
  const words = title.trim();
  const subject =
    words.slice(0, head.length).toLowerCase() === head.toLowerCase() &&
    /^[\s:-]/.test(words.slice(head.length))
      ? words.slice(head.length).replace(/^[\s:-]+/, "")
      : words;
  const seed = slugifyForWorkspaceName([head, subject].join(" ")) || "task";
  const used = new Set([...taken].map((name) => name.trim().toLowerCase()));
  if (!used.has(seed)) return seed;
  let suffix = 2;
  while (used.has(seed + "-" + suffix)) suffix++;
  return seed + "-" + suffix;
}

/** Git refuses a branch that ends in ".lock". */
export const sourceBranch = (name: string) => (name.endsWith(".lock") ? name + "-work" : name);
