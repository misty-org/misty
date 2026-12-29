#!/usr/bin/env node
// Generates a Spotify-CDN-compatible index.json for `download-cef` / `CEF_DOWNLOAD_URL`
// from a directory of `cef_binary_<version>_<platform>_minimal.tar.bz2` release assets.
import { createHash } from "node:crypto";
import { createReadStream, readdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [cefVersion, assetsDir, outputPath] = process.argv.slice(2);
if (!cefVersion || !assetsDir || !outputPath) {
  console.error("Usage: node generate-index.mjs <cef_version> <assets_dir> <output_index.json>");
  process.exit(2);
}

const chromiumVersion = cefVersion.split("+chromium-")[1] ?? "";
const platforms = ["macosarm64", "macosx64", "windows64", "windowsarm64", "linux64", "linuxarm64"];

async function sha1Of(file) {
  const hash = createHash("sha1");
  await new Promise((resolve, reject) => {
    const stream = createReadStream(file);
    stream.on("data", (chunk) => hash.update(chunk));
    stream.on("error", reject);
    stream.on("end", resolve);
  });
  return hash.digest("hex");
}

const files = readdirSync(assetsDir);
const index = {};
for (const platform of platforms) {
  const archive = files.find(
    (name) => name.includes(`_${platform}_minimal.tar.bz2`) && !name.endsWith(".sha256"),
  );
  if (!archive) {
    index[platform] = { versions: [] };
    continue;
  }
  const fullPath = join(assetsDir, archive);
  const sha1 = await sha1Of(fullPath);
  const size = statSync(fullPath).size;
  index[platform] = {
    versions: [
      {
        channel: "stable",
        cef_version: cefVersion,
        chromium_version: chromiumVersion,
        files: [
          {
            type: "minimal",
            name: archive,
            sha1,
            size,
          },
        ],
      },
    ],
  };
}

writeFileSync(outputPath, `${JSON.stringify(index, null, 2)}\n`);
console.log(`Wrote ${outputPath} for ${cefVersion}`);
