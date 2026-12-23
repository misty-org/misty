import { applyEdits, folderOf, inFolder, nameOf, type FoundText, type WorkspaceEntry, type WorkspaceFileRequests } from "@misty/work/files/workspace_files";
import type { AppRequests } from "@misty/work/host/app_requests";
import { Refused } from "@misty/work/host/refused";
import { Asset } from "expo-asset";
import { File } from "expo-file-system";
import palette from "../../assets/samples/winter-palette.jpg";
import postage from "../../assets/samples/december-postage.pdf";
import { workspaceIds } from "./sample_ids";
import { sampleText } from "./sample_repository";

// Invented files that answer like the Misty app does. Delete this file when the real client lands.

/** A folder, a text, or an asset packed into the app. */
type Kept = { folder: true } | { text: string } | { asset: number } | { bytes: number };
const now = Date.now();
const lines = (...text: string[]) => `${text.join("\n")}\n`;
const folder: Kept = { folder: true };

const trees: Record<string, Record<string, Kept>> = {
  [workspaceIds.storefront]: {
    docs: folder,
    "docs/Release checklist.md": { text: lines("# Release checklist", "", "Before every release:", "", "- [x] Run the checkout on every payment method", "- [x] Compare the tax totals with last month’s", "- [ ] Write the release notes", "", "## After it is out", "", "Watch the error page for an hour. If **refunds** fail, roll back first and look for the cause later.", "", "```ts", "applyPromo(50, { code: \"SNOW\", percent: 20 }, \"DE\");", "```") },
    "docs/december-postage.pdf": { asset: postage },
    node_modules: folder,
    public: folder,
    "public/winter-palette.jpg": { asset: palette },
    "public/launch.mov": { bytes: 48_300_000 },
    src: folder,
    "src/checkout": folder,
    "src/checkout/promo.ts": { text: sampleText(workspaceIds.storefront, "src/checkout/promo.ts") },
    "src/checkout/summary.tsx": { text: lines('import { applyPromo, type Promo } from "./promo";', "", "export function Summary({ total, promo }: { total: number; promo?: Promo }) {", "  const paid = promo ? applyPromo(total, promo, \"DE\") : total;", "  return (", "    <section>", "      <h2>Your order</h2>", "      <p>{paid.toFixed(2)} €</p>", "      {promo ? <p>{promo.code} takes {promo.percent}% off</p> : null}", "    </section>", "  );", "}") },
    "src/payments": folder,
    "src/payments/tax.ts": { text: lines('export type Region = "DE" | "FR" | "US";', "", "const rates: Record<Region, number> = { DE: 0.19, FR: 0.2, US: 0 };", "", "/** What a region adds to a price. */", "export const taxFor = (price: number, region: Region) => price * rates[region];") },
    "src/empty": folder,
    ".env.example": { text: "STRIPE_KEY=\nDATABASE_URL=\n" },
    "package.json": { text: `${JSON.stringify({ name: "storefront", private: true, scripts: { dev: "next dev", test: "vitest run" }, dependencies: { next: "17.0.1", stripe: "21.3.0" } }, null, 2)}\n` },
    "README.md": { text: lines("# Storefront", "", "The shop’s checkout and catalog.", "", "1. `npm install`", "2. `npm run dev`") },
    "server.log": { text: Array.from({ length: 9000 }, (_, at) => `[${new Date(now - (9000 - at) * 4000).toISOString()}] GET /checkout/${at % 90} 200 ${(at * 37) % 400}ms`).join("\n") },
  },
  [workspaceIds.notes]: {},
};
const ignored = new Set(["node_modules", "server.log"]);
/** Saving this one is refused once, because someone changed it meanwhile. */
let changesFirst: string | undefined = "src/checkout/summary.tsx";

const treeOf = (workspace: string) => (trees[workspace] ??= { "README.md": { text: "# Notes for people who work here\n" } });
const revisionOf = (kept: Kept) => {
  const said = JSON.stringify(kept);
  let sum = said.length;
  for (let at = 0; at < said.length; at++) sum = (sum * 31 + said.charCodeAt(at)) >>> 0;
  return sum.toString(16);
};
function keptAt(workspace: string, path: string) {
  const kept = treeOf(workspace)[path];
  if (!kept) throw new Refused("This file isn’t in the workspace anymore.");
  return kept;
}

export const samplePaths = (workspace: string) =>
  Object.entries(treeOf(workspace)).filter(([path]) => !ignored.has(path)).map(([path, kept]) => ({ path, isDir: "folder" in kept }));

export const fileSamples: { [Op in keyof WorkspaceFileRequests]: (args: AppRequests[Op]["args"]) => AppRequests[Op]["answer"] | Promise<AppRequests[Op]["answer"]> } = {
  "workspace.files.list": ({ workspace, path }) => ({
    entries: Object.entries(treeOf(workspace))
      .filter(([each]) => folderOf(each) === path)
      .map(([each, kept]): WorkspaceEntry => ({ name: nameOf(each), isDir: "folder" in kept, ignored: ignored.has(each), revision: revisionOf(kept) }))
      .sort((a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name)),
  }),
  "workspace.files.read": async ({ workspace, path }) => {
    const kept = keptAt(workspace, path);
    if ("folder" in kept) throw new Refused("That is a folder.");
    if ("text" in kept) return { kind: "text", text: kept.text.slice(0, 200_000), size: kept.text.length, changedAt: now, revision: revisionOf(kept), truncated: kept.text.length > 200_000 };
    if ("bytes" in kept) return { kind: "binary", size: kept.bytes, changedAt: now, truncated: false };
    const { localUri } = await Asset.fromModule(kept.asset).downloadAsync();
    const file = new File(localUri ?? "");
    return { kind: "binary", data: await file.base64(), size: file.size, changedAt: now, truncated: false };
  },
  "workspace.files.save": ({ workspace, path, revision, edits }) => {
    const kept = keptAt(workspace, path);
    if (!("text" in kept)) throw new Refused("This file can only be changed on the computer.");
    if (path === changesFirst) {
      changesFirst = undefined;
      kept.text = kept.text.replace("Your order", "Order summary");
    }
    if (revisionOf(kept) !== revision) throw new Refused("This file changed on that computer after you opened it.", "changed");
    kept.text = applyEdits(kept.text, edits);
    return { revision: revisionOf(kept) };
  },
  "workspace.files.search": ({ workspace, query }) => {
    const hits = Object.entries(treeOf(workspace)).flatMap(([path, kept]) =>
      !("text" in kept) || ignored.has(path)
        ? []
        : kept.text.split("\n").flatMap((text, at): FoundText[] => {
            const column = text.toLowerCase().indexOf(query.toLowerCase());
            return column < 0 ? [] : [{ path, line: at + 1, column: column + 1, text, highlight: [column, column + query.length] }];
          }),
    );
    return { hits, more: false };
  },
  "workspace.files.change": ({ workspace, change }) => {
    const tree = treeOf(workspace);
    const { path } = change;
    const free = (next: string) => {
      if (tree[next]) throw new Refused("An item with that name already exists.");
      return next;
    };
    const under = (from: string) => Object.keys(tree).filter((each) => each === from || each.startsWith(`${from}/`));
    if (change.action === "createFile") tree[free(path)] = { text: "" };
    else if (change.action === "createFolder") tree[free(path)] = folder;
    else if (change.action === "trash") for (const each of under(path)) delete tree[each];
    else {
      const name = nameOf(path);
      const to = free(inFolder(folderOf(path), change.action === "rename" ? change.name : name.replace(/(\.[^.]+)?$/, " copy$1")));
      for (const each of under(path)) {
        tree[to + each.slice(path.length)] = { ...tree[each]! };
        if (change.action === "rename") delete tree[each];
      }
    }
    return { done: true };
  },
};
