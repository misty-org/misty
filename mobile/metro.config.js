const path = require("node:path");
const { getDefaultConfig } = require("expo/metro-config");
const { withUniwindConfig } = require("uniwind/metro");

const config = getDefaultConfig(__dirname);
const ui = path.resolve(__dirname, "../../misty-ui");
const entry = path.join(__dirname, "index.ts");

config.watchFolders = [...(config.watchFolders ?? []), path.join(ui, "native"), path.join(ui, "src")];

// The paths in tsconfig.json only tell TypeScript where types are; this is what the app resolves.
// misty-ui has its own React for the desktop, so what it imports here comes from this app instead.
config.resolver.resolveRequest = (context, name, platform) => {
  if (name.startsWith("@/")) return context.resolveRequest(context, path.join(__dirname, "src", name.slice(2)), platform);
  const shared = context.originModulePath.startsWith(ui + path.sep) && !/^[./]/.test(name);
  return context.resolveRequest(shared ? { ...context, originModulePath: entry } : context, name, platform);
};

module.exports = withUniwindConfig(config, { cssEntryFile: "./global.css", polyfills: { rem: 16 } });
