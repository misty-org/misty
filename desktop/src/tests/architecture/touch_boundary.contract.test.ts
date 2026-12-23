import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { desktopPath, sourcePath, walk } from "./repository_policy";

const sourceFiles = walk("src", new Set([".ts", ".tsx"]))
  .map(desktopPath)
  .filter((file) => !/\.test\.tsx?$/.test(file));

const phoneLayout = /^src\/mobile\//;

const gestureParts = new Set([
  "usePan",
  "useSwipe",
  "useLongPress",
  "usePinch",
  "useEdgePan",
  "createMover",
  "arena",
]);

const frozen: Record<string, string[]> = {};

function uiImports(text: string): string[] {
  return [
    ...text.matchAll(/import\s+(?:type\s+)?\{([^}]*)\}\s*from\s*["']@misty\/ui["']/g),
  ].flatMap((found) =>
    found[1]
      .split(",")
      .map(
        (part) =>
          part
            .trim()
            .replace(/^type\s+/, "")
            .split(/\s+as\s+/)[0],
      )
      .filter(Boolean),
  );
}

function touchScoped(file: string, text: string): boolean {
  if (phoneLayout.test(file)) return true;
  return uiImports(text).some((name) => name === "useTouch" || name === "useFormFactor");
}

function handlersIn(text: string): string[] {
  const props = [...text.matchAll(/\b(on(?:Pointer|Touch)\w*)\s*=/g)].map((found) => found[1]);
  const listeners = [
    ...text.matchAll(/addEventListener\(\s*["'`]((?:pointer|touch)\w*)["'`]/g),
  ].map((found) => `addEventListener("${found[1]}")`);
  const parts = uiImports(text).filter((name) => gestureParts.has(name));
  return [...new Set([...props, ...listeners, ...parts])].sort();
}

const found = Object.fromEntries(
  sourceFiles.flatMap((file) => {
    const text = readFileSync(sourcePath(file), "utf8");
    if (!touchScoped(file, text)) return [];
    const handlers = handlersIn(text);
    return handlers.length ? [[file, handlers] as const] : [];
  }),
) as Record<string, string[]>;

describe("touch boundary contract", () => {
  it("leaves every touch gesture of the phone's screens to @misty/ui's touch pieces", () => {
    const failures = Object.entries(found).flatMap(([file, handlers]) =>
      handlers
        .filter((handler) => !(frozen[file] ?? []).includes(handler))
        .map((handler) => `${file}: ${handler}`),
    );
    expect(
      failures,
      `Use StackNavigator, BottomSheet, SwipeRow, ContextMenu or RowActions instead of a handler of the screen's own:\n${failures.join("\n")}`,
    ).toEqual([]);
  });

  it("only shrinks the handlers it still lets through", () => {
    const stale = Object.entries(frozen).flatMap(([file, handlers]) =>
      handlers
        .filter((handler) => !(found[file] ?? []).includes(handler))
        .map((handler) => `${file}: ${handler}`),
    );
    expect(stale, `Remove these from the frozen list:\n${stale.join("\n")}`).toEqual([]);
  });
});
