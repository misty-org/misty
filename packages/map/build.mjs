// Packs the map of where photos were taken for the phone app:
//   npm run map      in misty/mobile
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { pack } from "../boards/pack.mjs";

/** The map engine works in a worker of its own, which has no address here. The page makes one from the text. */
const packedWorker = {
  name: "packed-map-worker",
  enforce: "pre",
  load(id) {
    if (!id.endsWith("maplibre-gl-worker.mjs?url")) return;
    const text = readFileSync(id.slice(0, -"?url".length), "utf8").replace(/\n?\/\/# sourceMappingURL=\S+\s*$/, "\n");
    return `export default URL.createObjectURL(new Blob([${JSON.stringify(text)}], { type: "text/javascript" }));`;
  },
};

await pack(path.dirname(fileURLToPath(import.meta.url)), "map/map.html", [packedWorker]);
