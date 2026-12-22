import { readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const harness = join(dirname(fileURLToPath(import.meta.url)), "..");
const runtime = join(harness, "crates/page-runtime");

export interface PageScript {
  source: string;
  output: string;
}

const group = (folder: string, into: string): PageScript[] =>
  readdirSync(join(runtime, "ts", folder))
    .filter((name) => name.endsWith(".ts"))
    .sort()
    .map((name) => ({
      source: join(runtime, "ts", folder, name),
      output: join(runtime, "js", into, name.replace(/\.ts$/, ".js")),
    }));

export const pageScripts = (): PageScript[] => [
  ...group("harness", ""),
  ...group("browser", "browser"),
];

const EXPRESSION = "export default ";

export function buildPageScript(source: string): string {
  const code = ts.transpileModule(readFileSync(source, "utf8"), {
    fileName: source,
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext, moduleDetection: ts.ModuleDetectionKind.Legacy },
  }).outputText;
  if (!code.startsWith(EXPRESSION)) return code;
  return code.slice(EXPRESSION.length).trimEnd().replace(/;$/, "");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const script of pageScripts()) {
    mkdirSync(dirname(script.output), { recursive: true });
    writeFileSync(script.output, buildPageScript(script.source));
    console.log(`wrote ${relative(harness, script.output)}`);
  }
}
