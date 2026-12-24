const path = require("node:path");
const { getDefaultConfig } = require("expo/metro-config");
const { withUniwindConfig } = require("uniwind/metro");

// Uniwind finds the stylesheet from the folder Metro was started in. From another one, the app would have no styles.
process.chdir(__dirname);

const config = getDefaultConfig(__dirname);
const ui = path.resolve(__dirname, "../../misty-ui");
const work = path.resolve(__dirname, "../packages/work");
const entry = path.join(__dirname, "index.ts");

// Metro keeps its cache in a folder every copy of this project shares, so one copy can spoil another's. Each has its own here.
config.cacheStores = ({ FileStore }) => [new FileStore({ root: path.join(__dirname, "node_modules/.cache/metro") })];

config.watchFolders = [...(config.watchFolders ?? []), path.join(ui, "native"), path.join(ui, "src"), work];

// Files the Library's samples come in. Metro packs them as they are.
config.resolver.assetExts.push("docx", "xlsx", "pptx", "csv", "md", "txt", "canvas", "excalidraw", "html");

// The paths in tsconfig.json only tell TypeScript where types are; this is what the app resolves.
// misty-ui has its own React for the desktop, so what it and the shared agent code import here comes from
// this app instead. Both share a few files of misty-ui that don't draw.
const uiParts = {
  "@misty/ui/conversation": "src/patterns/channel/conversation_contract.ts",
  "@misty/ui/diff-input": "src/patterns/diff_input.ts",
  "@misty/ui/review": "src/patterns/review_contract.ts",
  "@misty/ui/tasks": "src/patterns/task_contract.ts",
  "@misty/ui/usage": "src/patterns/usage_contract.ts",
};
// The desktop draws diffs with the rest of this package, which needs a page. The phone only reads them with it.
const diffReader = path.join(__dirname, "modules/diff_reader.js");
config.resolver.resolveRequest = (context, name, platform) => {
  if (name.startsWith("@/")) return context.resolveRequest(context, path.join(__dirname, "src", name.slice(2)), platform);
  if (uiParts[name]) return context.resolveRequest(context, path.join(ui, uiParts[name]), platform);
  if (name === "@pierre/diffs") return context.resolveRequest(context, diffReader, platform);
  if (name.startsWith("@misty/work/")) return context.resolveRequest(context, path.join(work, "src", `${name.slice(12)}.ts`), platform);
  const from = context.originModulePath;
  const shared = (from.startsWith(ui + path.sep) || from.startsWith(work + path.sep)) && !/^[./]/.test(name);
  return context.resolveRequest(shared ? { ...context, originModulePath: entry } : context, name, platform);
};

module.exports = withUniwindConfig(config, { cssEntryFile: "./global.css", polyfills: { rem: 16 } });
