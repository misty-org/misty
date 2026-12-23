import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));

export const themePath = resolve(root, "node_modules/@misty/ui/styles/theme.css");
export const swiftPath = resolve(root, "desktop/src-tauri/native/ios/widgets/shared/Tokens.swift");
export const androidPath = resolve(
  root,
  "desktop/src-tauri/native/android/theme/src/main/res/values/misty_colors.xml",
);

export type Scheme = "dark" | "light";
export type Rgba = { r: number; g: number; b: number; a: number };
export type Palette = Record<TokenName, Rgba>;

export const tokens = {
  window: "--misty-theme-workspace",
  page: "--misty-theme-bg",
  frame: "--misty-theme-sidebar",
  card: "--misty-theme-card",
  border: "--misty-theme-border",
  border_strong: "--misty-theme-border-strong",
  text: "--misty-theme-text",
  text_bright: "--misty-theme-text-bright",
  text_muted: "--misty-theme-text-muted",
  danger: "--misty-theme-danger",
  control_active: "--color-control-active",
  idle: "--tone-idle",
  working: "--tone-working",
  waiting: "--tone-waiting",
  failed: "--tone-failed",
  done: "--tone-done",
} as const;

export type TokenName = keyof typeof tokens;

type Declarations = Map<string, string>;

function stripComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

function topLevelRules(css: string): Array<{ selector: string; body: string }> {
  const rules: Array<{ selector: string; body: string }> = [];
  let depth = 0;
  let start = 0;
  let selector = "";
  for (let index = 0; index < css.length; index += 1) {
    const char = css[index];
    if (char === "{") {
      if (depth === 0) {
        selector = css.slice(start, index).trim();
        start = index + 1;
      }
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        rules.push({ selector, body: css.slice(start, index) });
        start = index + 1;
      }
    } else if (char === ";" && depth === 0) {
      start = index + 1;
    }
  }
  return rules;
}

function declarations(body: string, into: Declarations) {
  if (body.includes("{")) throw new Error("A token block holds a nested rule");
  for (const part of body.split(";")) {
    const colon = part.indexOf(":");
    if (colon < 0) continue;
    const name = part.slice(0, colon).trim();
    if (name.startsWith("--")) into.set(name, part.slice(colon + 1).trim());
  }
}

export function themeDeclarations(css: string): Record<Scheme, Declarations> {
  const dark: Declarations = new Map();
  const light: Declarations = new Map();
  for (const rule of topLevelRules(stripComments(css))) {
    if (rule.selector === ":root" || /^@theme(\s+inline)?$/.test(rule.selector)) {
      declarations(rule.body, dark);
    }
  }
  for (const [name, value] of dark) light.set(name, value);
  for (const rule of topLevelRules(stripComments(css))) {
    if (rule.selector === ':root[data-theme="light"]') declarations(rule.body, light);
  }
  return { dark, light };
}

function splitArguments(value: string): string[] {
  const parts: string[] = [];
  let depth = 0;
  let start = 0;
  for (let index = 0; index < value.length; index += 1) {
    const char = value[index];
    if (char === "(") depth += 1;
    else if (char === ")") depth -= 1;
    else if (char === "," && depth === 0) {
      parts.push(value.slice(start, index).trim());
      start = index + 1;
    }
  }
  parts.push(value.slice(start).trim());
  return parts;
}

function call(value: string, name: string): string | null {
  const prefix = `${name}(`;
  if (!value.startsWith(prefix) || !value.endsWith(")")) return null;
  return value.slice(prefix.length, -1);
}

function hex(value: string): Rgba | null {
  const match = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(value);
  if (!match) return null;
  const digits =
    match[1].length === 3 ? [...match[1]].map((digit) => digit + digit).join("") : match[1];
  return {
    r: Number.parseInt(digits.slice(0, 2), 16) / 255,
    g: Number.parseInt(digits.slice(2, 4), 16) / 255,
    b: Number.parseInt(digits.slice(4, 6), 16) / 255,
    a: 1,
  };
}

function mixPart(part: string): { color: string; share: number | null } {
  const match = /^(.*?)\s+([\d.]+)%$/.exec(part);
  return match
    ? { color: match[1].trim(), share: Number(match[2]) / 100 }
    : { color: part, share: null };
}

function mix(first: Rgba, firstShare: number, second: Rgba, secondShare: number): Rgba {
  const total = firstShare + secondShare;
  const p = firstShare / total;
  const q = secondShare / total;
  const alpha = first.a * p + second.a * q;
  const channel = (key: "r" | "g" | "b") =>
    alpha === 0 ? 0 : (first[key] * first.a * p + second[key] * second.a * q) / alpha;
  return { r: channel("r"), g: channel("g"), b: channel("b"), a: alpha * Math.min(1, total) };
}

export function resolveColor(value: string, scope: Declarations, seen: string[] = []): Rgba {
  const text = value.trim();
  if (text === "transparent") return { r: 0, g: 0, b: 0, a: 0 };
  const plain = hex(text);
  if (plain) return plain;
  const variable = call(text, "var");
  if (variable !== null) {
    const name = splitArguments(variable)[0];
    if (seen.includes(name)) throw new Error(`${name} refers to itself`);
    const found = scope.get(name);
    if (found === undefined) throw new Error(`${name} is not in theme.css`);
    return resolveColor(found, scope, [...seen, name]);
  }
  const mixed = call(text, "color-mix");
  if (mixed !== null) {
    const [space, a, b] = splitArguments(mixed);
    if (space !== "in srgb" || a === undefined || b === undefined) {
      throw new Error(`Only color-mix in srgb of two colors is read: ${text}`);
    }
    const first = mixPart(a);
    const second = mixPart(b);
    const firstShare = first.share ?? (second.share === null ? 0.5 : 1 - second.share);
    const secondShare = second.share ?? 1 - firstShare;
    return mix(
      resolveColor(first.color, scope, seen),
      firstShare,
      resolveColor(second.color, scope, seen),
      secondShare,
    );
  }
  throw new Error(`Can't read the color ${text}`);
}

export function nativePalettes(css: string): Record<Scheme, Palette> {
  const scopes = themeDeclarations(css);
  const palette = (scheme: Scheme) =>
    Object.fromEntries(
      Object.entries(tokens).map(([name, variable]) => [
        name,
        resolveColor(`var(${variable})`, scopes[scheme]),
      ]),
    ) as Palette;
  return { dark: palette("dark"), light: palette("light") };
}

function byte(value: number): string {
  return Math.round(Math.min(1, Math.max(0, value)) * 255)
    .toString(16)
    .padStart(2, "0")
    .toUpperCase();
}

function unit(value: number): string {
  return (Math.round(Math.min(1, Math.max(0, value)) * 10000) / 10000).toString();
}

function camel(name: string): string {
  return name.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase());
}

const generated = "@generated by misty/tasks/native_tokens.ts from @misty/ui's styles/theme.css";

export function swiftTokens(palettes: Record<Scheme, Palette>): string {
  const names = Object.keys(tokens) as TokenName[];
  const palette = (scheme: Scheme) =>
    names
      .map((name) => {
        const { r, g, b, a } = palettes[scheme][name];
        return `    ${camel(name)}: Color(.sRGB, red: ${unit(r)}, green: ${unit(g)}, blue: ${unit(b)}, opacity: ${unit(a)})`;
      })
      .join(",\n");
  return [
    `// ${generated}`,
    "import SwiftUI",
    "",
    "struct MistyPalette {",
    ...names.map((name) => `  let ${camel(name)}: Color`),
    "}",
    "",
    "enum MistyTokens {",
    "  static let dark = MistyPalette(",
    palette("dark"),
    "  )",
    "",
    "  static let light = MistyPalette(",
    palette("light"),
    "  )",
    "",
    "  static func palette(for scheme: ColorScheme) -> MistyPalette {",
    "    scheme == .light ? light : dark",
    "  }",
    "}",
    "",
  ].join("\n");
}

export function androidColors(palettes: Record<Scheme, Palette>): string {
  const names = Object.keys(tokens) as TokenName[];
  const color = (name: string, { r, g, b, a }: Rgba) =>
    `    <color name="${name}">#${byte(a)}${byte(r)}${byte(g)}${byte(b)}</color>`;
  return [
    '<?xml version="1.0" encoding="utf-8"?>',
    `<!-- ${generated} -->`,
    "<resources>",
    ...names.map((name) => color(`misty_${name}`, palettes.dark[name])),
    ...names.map((name) => color(`misty_light_${name}`, palettes.light[name])),
    "</resources>",
    "",
  ].join("\n");
}

export function nativeTokenFiles(css = readFileSync(themePath, "utf8")) {
  const palettes = nativePalettes(css);
  return [
    { path: swiftPath, content: swiftTokens(palettes) },
    { path: androidPath, content: androidColors(palettes) },
  ];
}

if (fileURLToPath(import.meta.url) === resolve(process.argv[1] ?? "")) {
  for (const file of nativeTokenFiles()) {
    mkdirSync(dirname(file.path), { recursive: true });
    writeFileSync(file.path, file.content);
    console.log(`Wrote ${relative(root, file.path)}`);
  }
}
