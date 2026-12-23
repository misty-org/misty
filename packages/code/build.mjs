// Packs the code editor for the phone app:
//   npm run code      in misty/mobile
import path from "node:path";
import { fileURLToPath } from "node:url";
import { pack } from "../boards/pack.mjs";

await pack(path.dirname(fileURLToPath(import.meta.url)), "code/code.html");
