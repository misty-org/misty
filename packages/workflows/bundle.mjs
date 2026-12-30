// Puts the engine and the runner of people's own code into the background program, which carries them as text.
import { build } from "esbuild";
import { fileURLToPath } from "node:url";

const place = (path) => fileURLToPath(new URL(path, import.meta.url));
const into = place("../../desktop/src-tauri/crates/misty-agents/src/workflows/js");

for (const name of ["engine", "code"])
  await build({
    entryPoints: [place(`src/runtime/${name}_entry.ts`)],
    outfile: `${into}/${name}.js`,
    bundle: true,
    minify: true,
    format: "iife",
    platform: "neutral",
    target: "es2022",
    legalComments: "none",
  });
