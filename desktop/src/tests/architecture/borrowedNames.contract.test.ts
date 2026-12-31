import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const borrowed =
  /t3 ?code|herdr|\borca\b|casual ?office|\bcasual[-_](?:doc|calc|slide)|opencalc|opencanvas|openslide|openpresent|\bopendoc\b|skydive|heyclicky|spacedrive/i;

// Copyright lines the original authors wrote have to stay, with the "adapted from" line some of
// them start on, and documents saved by earlier versions still carry the old format names.
const allowed =
  /copyright|^\/\/ .*adapted from spacedrive's crates\/|org\.casualoffice\.normalized-json|vnd\.casualoffice\.document\+json/i;

const skipped = /(^|\/)NOTICE$|lock(?:\.json)?$|borrowed_names\.contract\.test\.ts$/;

function trackedFiles(): string[] {
  return execFileSync("git", ["ls-files", "-z"], { encoding: "utf8", maxBuffer: 1 << 26 })
    .split("\0")
    .filter((file) => file && !skipped.test(file) && existsSync(file));
}

describe("borrowed names contract", () => {
  it("keeps other projects' names out of Misty's files, except in NOTICE", () => {
    const failures = trackedFiles().flatMap((file) => {
      const named = borrowed.test(file) ? [file] : [];
      const text = readFileSync(file, "utf8");
      if (text.includes("\0") || !borrowed.test(text)) return named;
      return [
        ...named,
        ...text
          .split("\n")
          .flatMap((line, index) =>
            borrowed.test(line) && !allowed.test(line)
              ? [`${file}:${index + 1}: ${line.trim().slice(0, 120)}`]
              : [],
          ),
      ];
    });
    expect(failures, failures.join("\n")).toEqual([]);
  });
});
