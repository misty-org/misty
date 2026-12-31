// Opens the services that workflows can use, so they can be read and changed, and packs them again.
//   node tasks/workflow_services.ts unpack <folder>
//   node tasks/workflow_services.ts pack <folder>
// The pack was made once from Sim's integrations (see NOTICE), and that program isn't in this repository.
// `list.json` names every service, `forms/` has each one's fields, and `modules/` the minified code that calls it.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { gunzipSync, gzipSync } from "node:zlib";

const packed = fileURLToPath(
  new URL(
    "../desktop/src-tauri/crates/misty-agents/src/workflows/services.pack.gz",
    import.meta.url,
  ),
);

/** The file an entry of the pack is kept in while it is unpacked. */
function fileOf(name: string): string {
  if (name === ":list") return "list.json";
  if (name.startsWith(":form/")) return `forms/${name.slice(":form/".length)}.json`;
  return `modules/${name}.js`;
}

function nameOf(file: string): string {
  if (file === "list.json") return ":list";
  if (file.startsWith("forms/")) return `:form/${file.slice("forms/".length, -".json".length)}`;
  if (file.startsWith("modules/")) return file.slice("modules/".length, -".js".length);
  throw new Error(`${file} doesn't belong in the pack.`);
}

function unpack(folder: string) {
  const lines = gunzipSync(readFileSync(packed)).toString("utf8").split("\n").filter(Boolean);
  for (const line of lines) {
    const [name, text] = JSON.parse(line) as [string, string];
    const path = join(folder, fileOf(name));
    mkdirSync(dirname(path), { recursive: true });
    const readable = path.endsWith(".json")
      ? `${JSON.stringify(JSON.parse(text), null, 2)}\n`
      : text;
    writeFileSync(path, readable);
  }
  console.log(`Unpacked ${lines.length} entries into ${folder}.`);
}

function pack(folder: string) {
  const files = readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && /\.(?:json|js)$/.test(entry.name))
    .map((entry) =>
      join(entry.parentPath, entry.name)
        .slice(join(folder, sep).length)
        .replaceAll(sep, "/"),
    )
    .sort();
  if (!files.includes("list.json")) throw new Error(`${folder} has no list.json.`);
  const lines = files.map((file) => {
    const text = readFileSync(join(folder, file), "utf8");
    return JSON.stringify([
      nameOf(file),
      file.endsWith(".json") ? JSON.stringify(JSON.parse(text)) : text,
    ]);
  });
  writeFileSync(packed, gzipSync(`${lines.join("\n")}\n`, { level: 9 }));
  console.log(`Packed ${lines.length} entries.`);
}

const [command, folder] = process.argv.slice(2);
if (command === "unpack" && folder) unpack(folder);
else if (command === "pack" && folder) pack(folder);
else {
  console.error("Usage: node tasks/workflow_services.ts <unpack|pack> <folder>");
  process.exitCode = 1;
}
