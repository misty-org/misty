// Packs the terminal's screen for the phone app:
//   npm run terminal      in misty/mobile
import path from "node:path";
import { fileURLToPath } from "node:url";
import { pack } from "../boards/pack.mjs";

await pack(path.dirname(fileURLToPath(import.meta.url)), "terminal/terminal.html");
