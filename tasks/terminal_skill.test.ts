import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

function source(path: string) {
  return readFileSync(new URL("../packages/terminal-tui/" + path, import.meta.url), "utf8");
}

const skill = source("skills/herdr/SKILL.md");
const examples = Array.from(skill.matchAll(/```bash\n([\s\S]*?)\n```/g), (match) => match[1]!);

test("the embedded Herdr guide checks the inherited pane and executable before discovery", () => {
  assert.match(
    source("src/main.rs"),
    /const SKILL: &str = include_str!\("\.\.\/skills\/herdr\/SKILL.md"\)/,
  );
  assert.match(source("src/pane.rs"), /integration::apply_pane_base_env\(cmd\)/);
  assert.match(source("src/integration/env.rs"), /cmd\.env\("HERDR_BIN_PATH", executable\)/);
  const guard = examples[0]!;
  assert.ok(guard.includes('test "${HERDR_ENV:-}" = 1 &&'));
  assert.ok(guard.includes('case "${HERDR_BIN_PATH:-}" in'));
  assert.ok(guard.includes('/*) test -f "$HERDR_BIN_PATH" && test -x "$HERDR_BIN_PATH"'));
  assert.ok(guard.includes("*) false"));
  assert.equal(examples[1], '"$HERDR_BIN_PATH" --help');
});

test("all command examples use the quoted pane executable and avoid redirection placeholders", () => {
  const commands = examples
    .slice(1)
    .flatMap((block) => block.split("\n"))
    .filter((line) => !line.startsWith("printf "));
  assert.ok(commands.length >= 33);
  for (const command of commands) {
    assert.match(command, /^"\$HERDR_BIN_PATH" \S/);
    assert.doesNotMatch(command, /[<>]/);
  }
  assert.ok(commands.some((line) => line.includes('pane run "${PANE_ID:?}"')));
  assert.ok(commands.some((line) => line.includes('--machine "${MACHINE_ID:?}"')));
});
