import { readFileSync } from "node:fs";

const intelMac = "x86_64-apple-darwin";
const appleSiliconOnly = ["target/workers/misty-models"];

function targetOf(args: string[]): string | undefined {
  for (const [index, arg] of args.entries()) {
    if (arg === "--target" || arg === "-t") return args[index + 1];
    if (arg.startsWith("--target=")) return arg.slice("--target=".length);
  }
  return undefined;
}

export function withoutAppleSiliconHelpers(args: string[], config: string): string[] {
  if (args[0] !== "build" || targetOf(args) !== intelMac) return args;
  const bundle = (
    JSON.parse(readFileSync(config, "utf8")) as { bundle?: { externalBin?: string[] } }
  ).bundle;
  const externalBin = (bundle?.externalBin ?? []).filter((bin) => !appleSiliconOnly.includes(bin));
  return [...args, "--config", JSON.stringify({ bundle: { externalBin } })];
}
