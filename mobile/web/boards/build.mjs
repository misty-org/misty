// Packs the page and whiteboard editors for the phone app:
//   npm run boards      in misty/mobile
import tailwindcss from "@tailwindcss/vite";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { pack } from "./pack.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const fonts = path.resolve(here, "../../../node_modules/@excalidraw/excalidraw/dist/prod");

/** Excalidraw asks for its fonts by address. Here they are part of the page. Its Chinese one is 12 MB, so the phone's own is used. */
const packedFonts = {
  name: "packed-fonts",
  enforce: "pre",
  transform(code, id) {
    if (!id.includes("@excalidraw/excalidraw/dist")) return;
    return code.replace(/"(\.\/fonts\/[^"]+\.woff2)"/g, (_, font) =>
      font.includes("/Xiaolai/") ? '"local:"' : `"data:font/woff2;base64,${readFileSync(path.join(fonts, font)).toString("base64")}"`,
    );
  },
};

await pack(here, "boards/boards.html", [packedFonts, tailwindcss()]);
