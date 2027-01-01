import type { WindowAction } from "@misty/agent-kit/tools/windowActionsGenerated";
import type { WindowTool } from "./windowTools";

/** Everything in a file's tools that can be called as one. */
type Tools = Record<string, WindowTool>;

/** One tool of a file that loads with the first call, since each brings a part of the Hub's code. */
const from =
  <All extends Tools>(load: () => Promise<All>) =>
  (name: keyof All): WindowTool =>
  async (input, here) =>
    (await load())[name]!(input, here);

const extensions = from(async () => (await import("./hub/extensionTools")).extensionTools);
const engines = from(async () => (await import("./hub/engineTools")).engineTools);
const storage = from(async () => (await import("./hub/storageTools")).storageTools);
const git = from(async () => (await import("./hub/gitTools")).gitTools);
const devices = from(async () => (await import("./hub/computerTools")).deviceTools);
const server = from(async () => (await import("./hub/computerTools")).serverTools);
const health = from(async () => (await import("./hub/computerTools")).healthTools);

/**
 * What agents can do in the Hub. Permits, device trust, sign-ins and keys stay with the owner: no command here
 * changes them, and no answer shows a saved secret.
 */
export const hubTools = {
  "extensions.list": extensions("list"),
  "extensions.get": extensions("get"),
  "extensions.repos": extensions("repos"),
  "extensions.scan_repo": extensions("scanRepo"),
  "extensions.add_repo": extensions("addRepo"),
  "extensions.remove_repo": extensions("removeRepo"),
  "extensions.install": extensions("install"),
  "extensions.set_enabled": extensions("setEnabled"),
  "extensions.update": extensions("update"),
  "extensions.remove": extensions("remove"),

  "engines.list": engines("list"),
  "engines.get": engines("get"),
  "engines.set_enabled": engines("setEnabled"),
  "engines.update": engines("update"),
  "engines.configure": engines("configure"),
  "engines.use_channel": engines("useChannel"),
  "engines.remove_channel": engines("removeChannel"),
  "engines.update_account": engines("updateAccount"),
  "engines.guide": engines("guide"),
  "engines.set_guide": engines("setGuide"),

  "storage.list": storage("list"),
  "storage.update": storage("update"),
  "storage.rescan": storage("rescan"),
  "storage.disconnect": storage("disconnect"),
  "storage.backups": storage("backups"),
  "storage.set_backups": storage("setBackups"),
  "storage.back_up": storage("backUp"),

  "git.status": git("status"),
  "git.update": git("update"),
  "git.set_prefix": git("setPrefix"),

  "devices.list": devices("list"),
  "devices.add_server": devices("addServer"),
  "devices.remove_server": devices("removeServer"),

  "server.status": server("status"),
  "server.sync": server("sync"),
  "server.back_up": server("backUp"),
  "server.update": server("update"),

  "health.report": health("report"),

  "hub.open": async (input) => (await import("./hub/computerTools")).openHub(input),
} satisfies Partial<Record<WindowAction, WindowTool>>;
