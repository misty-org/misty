import type { WindowAction } from "@misty/agent-kit/tools/windowActionsGenerated";
import type { ownTools as OwnTools } from "./own";
import type { WindowTool } from "./windowTools";

/** One tool that loads with the first call, since these bring the code of whole pages. */
const own =
  (name: keyof typeof OwnTools): WindowTool =>
  async (input, here) => {
    const tools: Record<string, WindowTool> = (await import("./own")).ownTools;
    return tools[name]!(input, here);
  };

/** What agents do with the parts of Misty beside chats, code and the Hub. */
export const ownTools = {
  "workflows.list": own("workflows.list"),
  "workflows.get": own("workflows.get"),
  "workflows.blocks": own("workflows.blocks"),
  "workflows.save": own("workflows.save"),
  "workflows.deploy": own("workflows.deploy"),
  "workflows.undeploy": own("workflows.undeploy"),
  "workflows.delete": own("workflows.delete"),
  "workflows.run": own("workflows.run"),
  "workflows.runs": own("workflows.runs"),
  "workflows.run_get": own("workflows.run_get"),
  "workflows.cancel": own("workflows.cancel"),
  "workflows.versions": own("workflows.versions"),

  "tables.list": own("tables.list"),
  "tables.read": own("tables.read"),
  "tables.save": own("tables.save"),
  "tables.add_rows": own("tables.add_rows"),
  "tables.set_row": own("tables.set_row"),
  "tables.remove_rows": own("tables.remove_rows"),
  "tables.delete": own("tables.delete"),

  "knowledge.list": own("knowledge.list"),
  "knowledge.search": own("knowledge.search"),
  "knowledge.save": own("knowledge.save"),
  "knowledge.documents": own("knowledge.documents"),
  "knowledge.read": own("knowledge.read"),
  "knowledge.add": own("knowledge.add"),
  "knowledge.remove": own("knowledge.remove"),
  "knowledge.delete": own("knowledge.delete"),

  "jobs.list": own("jobs.list"),
  "jobs.control": own("jobs.control"),

  "albums.list": own("albums.list"),
  "albums.items": own("albums.items"),
  "albums.save": own("albums.save"),
  "albums.add": own("albums.add"),
  "albums.take_out": own("albums.take_out"),
  "albums.delete": own("albums.delete"),

  "copies.duplicates": own("copies.duplicates"),
  "copies.sizes": own("copies.sizes"),
  "copies.trash": own("copies.trash"),

  "syncs.list": own("syncs.list"),
  "syncs.add": own("syncs.add"),
  "syncs.run": own("syncs.run"),
  "syncs.remove": own("syncs.remove"),

  "goals.get": own("goals.get"),
  "goals.set": own("goals.set"),
  "goals.control": own("goals.control"),

  "turns.list": own("turns.list"),
  "turns.preview_undo": own("turns.preview_undo"),
  "turns.undo": own("turns.undo"),

  "background.list": own("background.list"),
  "background.stop": own("background.stop"),

  "processes.list": own("processes.list"),
  "processes.stop": own("processes.stop"),

  "history.list": own("history.list"),
  "history.forget": own("history.forget"),

  "voice.speak": own("voice.speak"),
  "voice.stop": own("voice.stop"),

  "chats.sharing": own("chats.sharing"),
  "chats.share": own("chats.share"),
  "chats.unshare": own("chats.unshare"),

  "workspaces.queue": own("workspaces.queue"),
  "workspaces.send": own("workspaces.send"),
  "workspaces.cancel": own("workspaces.cancel"),

  "issues.trackers": own("issues.trackers"),
  "issues.search": own("issues.search"),
  "issues.get": own("issues.get"),
  "issues.save": own("issues.save"),

  "app.switch_space": own("app.switch_space"),

  "usage.get": own("usage.get"),
  "build.fork_thread": own("build.fork_thread"),
  "worktree.leftovers": own("worktree.leftovers"),
  "worktree.sweep": own("worktree.sweep"),
} satisfies Partial<Record<WindowAction, WindowTool>>;
