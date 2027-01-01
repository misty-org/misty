const path = require("node:path");
const { getDefaultConfig } = require("expo/metro-config");
const { withUniwindConfig } = require("uniwind/metro");

// Uniwind finds the stylesheet from the folder Metro was started in. From another one, the app would have no styles.
process.chdir(__dirname);

const config = getDefaultConfig(__dirname);
const ui = path.resolve(__dirname, "../../misty-ui");
// Code the desktop app uses too, and where each package keeps it.
const shared = {
  "@misty/core/": path.resolve(__dirname, "../core"),
  "@misty/agent-kit/": path.resolve(__dirname, "../sdk/misty-agent-kit/src"),
  "@misty/live/": path.resolve(__dirname, "../sdk/misty-live/src"),
  "@misty/together/": path.resolve(__dirname, "../sdk/misty-together/src"),
};
const entry = path.join(__dirname, "index.ts");

// Metro keeps its cache in a folder every copy of this project shares, so one copy can spoil another's. Each has its own here.
config.cacheStores = ({ FileStore }) => [new FileStore({ root: path.join(__dirname, "node_modules/.cache/metro") })];

config.watchFolders = [...(config.watchFolders ?? []), path.join(ui, "mobile"), path.join(ui, "shared"), ...Object.values(shared)];

// Files the Library's samples come in. Metro packs them as they are.
config.resolver.assetExts.push("docx", "xlsx", "pptx", "csv", "md", "txt", "canvas", "excalidraw", "html");

// The paths in tsconfig.json only tell TypeScript where types are; this is what the app resolves.
// misty-ui has its own React for the desktop, so what it and the shared agent code import here comes from
// this app instead. Both share a few files of misty-ui that don't draw.
const uiParts = {
  "@misty-ui/shared/conversation": "patterns/channel/conversationContract",
  "@misty-ui/shared/diff-input": "patterns/diffInput",
  "@misty-ui/shared/review": "patterns/reviewContract",
  "@misty-ui/shared/tasks": "patterns/taskContract",
  "@misty-ui/shared/usage": "patterns/usageContract",
  "@misty-ui/shared/bot-faces": "icons/botSprites",
};
// The desktop draws diffs with the rest of this package, which needs a page. The phone only reads them with it.
const diffReader = path.join(__dirname, "modules/diffReader.js");
config.resolver.resolveRequest = (context, name, platform) => {
  if (name.startsWith("@/")) return context.resolveRequest(context, path.join(__dirname, "src", name.slice(2)), platform);
  if (name.startsWith("@misty-ui/shared/")) return context.resolveRequest(context, path.join(ui, "shared/src", `${uiParts[name] ?? name.slice(17)}.ts`), platform);
  if (name === "@pierre/diffs") return context.resolveRequest(context, diffReader, platform);
  for (const [start, folder] of Object.entries(shared))
    if (name.startsWith(start)) return context.resolveRequest(context, path.join(folder, `${name.slice(start.length)}.ts`), platform);
  const from = context.originModulePath;
  const outside = [ui, ...Object.values(shared)].some((folder) => from.startsWith(folder + path.sep)) && !/^[./]/.test(name);
  return context.resolveRequest(outside ? { ...context, originModulePath: entry } : context, name, platform);
};

module.exports = withUniwindConfig(config, { cssEntryFile: "./global.css", polyfills: { rem: 16 } });
