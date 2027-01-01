// Writes the licenses of everything the phone app is made with, for its "Third-party notices" page:
//   npm run licenses      in misty/mobile, after its packages change
import { existsSync, readFileSync, readdirSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { generateThirdPartyLicenseManifest, MISTY_OFFICE_NOTICES, type ThirdPartyLicenseEntry } from "./desktopLicenses.ts";

const root = fileURLToPath(new URL("..", import.meta.url));
const at = (...path: string[]) => resolve(root, ...path);
const read = (path: string) => readFileSync(at(path), "utf8");

/** The pages the app carries that are packed by themselves, with packages it doesn't name. */
const packed = ["boards", "code", "terminal"];

/** What those pages import, by where it is installed. */
function packedPackages(): string[] {
  const names = new Set<string>();
  for (const page of packed)
    for (const file of readdirSync(at("mobile/web", page, "src"), { recursive: true, encoding: "utf8" }))
      if (/\.[cm]?[jt]sx?$/.test(file) && !/\.test\./.test(file))
        for (const [, name] of read(`mobile/web/${page}/src/${file}`).matchAll(/(?:from|import)\s*\(?["']((?:@[^/"']+\/)?[^./"'@][^/"']*)/g))
          if (!name.startsWith("@/")) names.add(name);
  return [...names]
    .map((name) => [at("node_modules", name), at("../misty-ui/node_modules", name), at("mobile/node_modules", name)].find((folder) => existsSync(resolve(folder, "package.json"))))
    .filter((folder) => folder !== undefined)
    // misty-ui is a link here, and its own packages are installed beside the real folder.
    .map((folder) => realpathSync(folder));
}

const own = (name: string, license: string, files: string[], sourceUrl: string | null): ThirdPartyLicenseEntry => ({
  name,
  version: null,
  license,
  noticeText: files.map(read).join("\n\n"),
  kind: "custom",
  bundles: ["Phone"],
  sourceUrl,
});

export async function mobileLicenses() {
  const pages = packedPackages();
  const { entries } = await generateThirdPartyLicenseManifest({
    bundleName: "Phone",
    packageManifests: [at("mobile"), ...pages].map((folder) => ({ bundle: "Phone", path: resolve(folder, "package.json") })),
    bundledModuleIds: pages.map((folder) => resolve(folder, "package.json")),
    ownNotices: [
      own("Misty", "AGPL-3.0-or-later", ["NOTICE", "LICENSE"], "https://github.com/misty-org/misty"),
      own("Misty Office", "Apache-2.0", MISTY_OFFICE_NOTICES, null),
      own("Misty UI", "AGPL-3.0-or-later", ["../misty-ui/NOTICE", "../misty-ui/LICENSE"], null),
    ],
  });
  // Hundreds of packages come with the same few texts.
  const texts: string[] = [];
  const known = new Map<string, number>();
  const textAt = (text: string) => {
    if (!known.has(text)) known.set(text, texts.push(text) - 1);
    return known.get(text)!;
  };
  return { entries: entries.map(({ name, version, license, sourceUrl, noticeText }) => ({ name, version, license, sourceUrl, text: textAt(noticeText) })), texts };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const licenses = await mobileLicenses();
  const file = at("mobile/assets/licenses.json.txt");
  writeFileSync(file, `${JSON.stringify(licenses)}\n`);
  console.log(`${licenses.entries.length} licenses in ${file.slice(dirname(at(".")).length + 1)}`);
}
