import { commandOf } from "./toolResult";

/** What sort of step a tool is, which picks its glyph and how a run of steps counts it. */
export type ToolKind =
  | "command"
  | "read"
  | "search"
  | "edit"
  | "web"
  | "browser"
  | "tasks"
  | "agent"
  | "delete"
  | "send"
  | "question"
  | "skill"
  | "thought"
  | "finish"
  | "other";

type Verb = [running: string, done: string];
type EngineTool = [kind: ToolKind, verb: Verb, subject: string];

const run: Verb = ["Running", "Ran"];
const read: Verb = ["Reading", "Read"];
const search: Verb = ["Searching", "Searched"];
const list: Verb = ["Listing", "Listed"];
const edit: Verb = ["Editing", "Edited"];
const write: Verb = ["Writing", "Wrote"];
const update: Verb = ["Updating", "Updated"];

/** The names engines give the same few tools, without case, spaces or signs. The last word is only for a call that names nothing. */
const engineTools: Record<string, EngineTool> = {
  ...named(
    ["bash", "shell", "localshell", "execcommand", "command", "runcommand"],
    ["command", run, "a command"],
  ),
  ...named(
    ["runshellcommand", "runterminalcommand", "terminal", "execute"],
    ["command", run, "a command"],
  ),
  ...named(
    ["bashoutput", "taskoutput", "getterminaloutput"],
    ["command", read, "a command's output"],
  ),
  ...named(
    ["killshell", "killbash", "taskstop"],
    ["command", ["Stopping", "Stopped"], "a command"],
  ),
  ...named(
    ["read", "view", "readfile", "readmanyfiles", "viewfile", "readmediafile"],
    ["read", read, "a file"],
  ),
  ...named(["ls", "list", "listdir", "listdirectory", "listfiles"], ["search", list, "files"]),
  ...named(
    ["glob", "find", "findfiles", "filesearch", "globfilesearch"],
    ["search", search, "files"],
  ),
  ...named(
    ["grep", "search", "grepsearch", "searchfilecontent", "ripgrep", "codebasesearch"],
    ["search", search, "the code"],
  ),
  ...named(
    ["edit", "multiedit", "editfile", "replace", "searchreplace", "strreplace"],
    ["edit", edit, "a file"],
  ),
  ...named(
    ["strreplaceeditor", "replaceinfile", "strreplacebasededittool"],
    ["edit", edit, "a file"],
  ),
  ...named(["applypatch", "patch", "filechange"], ["edit", edit, "files"]),
  ...named(["write", "writefile", "createfile", "writetofile"], ["edit", write, "a file"]),
  ...named(["notebookedit", "editnotebook"], ["edit", edit, "a notebook"]),
  ...named(["webfetch", "fetch", "fetchurl", "readurlcontent"], ["web", read, "a page"]),
  ...named(["websearch", "googlewebsearch", "searchweb"], ["web", search, "the web"]),
  ...named(
    ["todowrite", "updateplan", "writetodos", "taskcreate", "taskupdate"],
    ["tasks", update, "the tasks"],
  ),
  ...named(["todoread", "tasklist", "taskget"], ["tasks", read, "the tasks"]),
  ...named(["task", "agent", "spawnagent", "spawnsubagent"], ["agent", run, "a sub-agent"]),
  ...named(["waitagent"], ["agent", ["Waiting for", "Waited for"], "a sub-agent"]),
  ...named(["sendinput", "sendmessage"], ["agent", ["Messaging", "Messaged"], "a sub-agent"]),
  ...named(["resumeagent"], ["agent", ["Resuming", "Resumed"], "a sub-agent"]),
  ...named(["closeagent"], ["agent", ["Closing", "Closed"], "a sub-agent"]),
  ...named(["skill", "activateskill"], ["skill", ["Using", "Used"], "a skill"]),
  ...named(["toolsearch"], ["other", ["Loading", "Loaded"], "more tools"]),
  ...named(
    ["askuserquestion", "askuser", "question"],
    ["question", ["Asking", "Asked"], "you a question"],
  ),
  ...named(["enterplanmode"], ["tasks", ["Starting", "Started"], "a plan"]),
  ...named(["exitplanmode"], ["tasks", ["Proposing", "Proposed"], "a plan"]),
  ...named(["think"], ["thought", ["Thinking", "Thought"], ""]),
  ...named(["imagegeneration"], ["other", ["Making", "Made"], "a picture"]),
};

function named(names: string[], tool: EngineTool): Record<string, EngineTool> {
  return Object.fromEntries(names.map((name) => [name, tool]));
}

const engineTool = (name: string): EngineTool | undefined => {
  const key = name.toLowerCase().replace(/[\s_-]+/g, "");
  return Object.hasOwn(engineTools, key) ? engineTools[key] : undefined;
};

/** The tool a call's whole title starts with ("Write `notes.txt`"), which some engines give as its name. */
const titledTool = (name: string) =>
  /\s/.test(name) ? engineTool(name.trim().split(/\s/, 1)[0]!) : undefined;

/** Whether a tool is an engine's own for changing a project's files. */
export const editsFiles = (name: string) => engineTool(name)?.[0] === "edit";

const verbs: Record<string, Verb> = {
  list,
  search,
  glob: search,
  grep: search,
  find: ["Finding", "Found"],
  query: ["Checking", "Checked"],
  read,
  get: read,
  open: ["Opening", "Opened"],
  navigate: ["Opening", "Opened"],
  look: ["Looking at", "Looked at"],
  snapshot: ["Looking at", "Looked at"],
  visual: ["Looking at", "Looked at"],
  screenshot: ["Capturing", "Captured"],
  scroll: ["Scrolling", "Scrolled"],
  wait: ["Waiting for", "Waited for"],
  inspect: ["Inspecting", "Inspected"],
  create: ["Creating", "Created"],
  add: ["Adding", "Added"],
  save: ["Saving", "Saved"],
  write,
  update,
  edit,
  rename: ["Renaming", "Renamed"],
  move: ["Moving", "Moved"],
  delete: ["Deleting", "Deleted"],
  remove: ["Removing", "Removed"],
  trash: ["Trashing", "Trashed"],
  restore: ["Restoring", "Restored"],
  click: ["Clicking", "Clicked"],
  type: ["Typing in", "Typed in"],
  send: ["Sending", "Sent"],
  invite: ["Inviting to", "Invited to"],
  ask: ["Asking", "Asked"],
  plan: ["Planning", "Planned"],
  fetch: ["Fetching", "Fetched"],
  run,
  execute: run,
  insert: ["Inserting", "Inserted"],
  set: ["Setting", "Set"],
  change: ["Changing", "Changed"],
  export: ["Exporting", "Exported"],
  play: ["Playing", "Played"],
  pause: ["Pausing", "Paused"],
  undo: ["Undoing", "Undid"],
  bake: run,
  fill: ["Filling in", "Filled in"],
  recall: ["Recalling", "Recalled"],
  close: ["Closing", "Closed"],
  use: ["Using", "Used"],
  show: ["Showing", "Showed"],
  hide: ["Hiding", "Hid"],
  focus: ["Going to", "Went to"],
  split: ["Splitting", "Split"],
  resize: ["Resizing", "Resized"],
  reopen: ["Opening again", "Opened again"],
  goto: ["Going to", "Went to"],
  reload: ["Reloading", "Reloaded"],
  hover: ["Pointing at", "Pointed at"],
  press: ["Pressing", "Pressed"],
  drag: ["Dragging", "Dragged"],
  select: ["Choosing", "Chose"],
  upload: ["Uploading", "Uploaded"],
  download: ["Downloading", "Downloaded"],
  eval: run,
  install: ["Installing", "Installed"],
  uninstall: ["Uninstalling", "Uninstalled"],
  launch: ["Starting", "Started"],
  stop: ["Stopping", "Stopped"],
  cancel: ["Stopping", "Stopped"],
  shutdown: ["Turning off", "Turned off"],
  deploy: ["Putting live", "Put live"],
  undeploy: ["Taking off", "Took off"],
  control: ["Changing", "Changed"],
  share: ["Sharing", "Shared"],
  unshare: ["Stopping the sharing of", "Stopped the sharing of"],
  forget: ["Forgetting", "Forgot"],
  speak: ["Saying", "Said"],
  clear: ["Clearing", "Cleared"],
  call: ["Calling", "Called"],
  sync: ["Syncing", "Synced"],
  disconnect: ["Disconnecting", "Disconnected"],
  comment: ["Commenting on", "Commented on"],
  reply: ["Replying in", "Replied in"],
  resolve: ["Resolving", "Resolved"],
  rerun: ["Running again", "Ran again"],
  duplicates: ["Finding", "Found"],
  duplicate: ["Copying", "Copied"],
  leave: ["Leaving", "Left"],
  join: ["Joining", "Joined"],
  answer: ["Answering", "Answered"],
  rsvp: ["Answering", "Answered"],
  react: ["Reacting to", "Reacted to"],
  vote: ["Voting in", "Voted in"],
  resend: ["Resending", "Resent"],
  forward: ["Forwarding", "Forwarded"],
  unread: ["Marking unread", "Marked unread"],
  around: ["Reading around", "Read around"],
  follow: ["Following", "Followed"],
  subscribe: ["Following", "Followed"],
  remind: ["Setting a reminder for", "Set a reminder for"],
  order: ["Ordering", "Ordered"],
  place: ["Moving", "Moved"],
  merge: ["Merging", "Merged"],
  archive: ["Putting away", "Put away"],
  switch: ["Switching", "Switched"],
  fork: ["Forking", "Forked"],
  sweep: ["Cleaning up", "Cleaned up"],
  leftovers: ["Finding", "Found"],
  push: ["Sending", "Sent"],
  audit: read,
  analytics: read,
  history: read,
  media: read,
  days: read,
  blocks: list,
  runs: list,
  versions: list,
  documents: list,
  items: list,
  sizes: list,
  sharing: list,
  queue: list,
  trackers: list,
  take: ["Taking out of", "Took out of"],
  voice: ["Setting", "Set"],
};

const uiSubjects: Record<string, string> = {
  "log.work": "notebook",
  file: "Files",
  files: "Files",
  library: "the Library",
  computers: "your computers",
  integration: "apps",
  folder: "shared folder",
  "space.member": "members",
  "browser.tab": "tabs",
  browser: "a page",
  note: "notebooks",
  message: "messages",
  "spaces.message": "a message",
  "spaces.messages": "messages",
  "spaces.thread": "a thread",
  "projects.task": "a task",
  "forge.issue": "an issue",
  "forge.pr": "a pull request",
  thread: "threads",
  space: "Spaces",
  spaces: "Spaces",
  agent: "agents",
  device: "signed-in sessions",
  screen: "a browser tab",
  "browser.form": "a form",
  "browser.snapshot": "a page",
  "browser.steps": "steps on a page",
  "browser.run": "a program on a page",
  "browser.visual": "a page's picture",
  "browser.wait.for": "a page",
  workflows: "workflows",
  "workflows.run": "a workflow",
  "workflows.run.get": "a workflow run",
  "workflows.runs": "workflow runs",
  "workflows.blocks": "the blocks of a workflow",
  "workflows.versions": "versions of a workflow",
  tables: "a table",
  "tables.rows": "rows of a table",
  "tables.row": "a row",
  knowledge: "a knowledge base",
  "knowledge.documents": "documents",
  jobs: "file work",
  albums: "an album",
  "albums.items": "an album",
  copies: "duplicate files",
  "copies.sizes": "what takes space",
  syncs: "synced folders",
  goals: "a goal",
  turns: "what a turn changed",
  "turns.preview": "a turn",
  background: "background work",
  processes: "programs",
  history: "browsing history",
  voice: "a text aloud",
  chats: "a chat",
  "chats.sharing": "who reads a chat",
  workspaces: "a shared workspace",
  "workspaces.queue": "a shared workspace",
  issues: "issues",
  "issues.trackers": "issue trackers",
  "forge.pr.diff": "a pull request's changes",
  "forge.pr.checks": "checks",
  "forge.check.log": "a check's log",
  "forge.checks": "checks",
  "forge.pr.threads": "review threads",
  "forge.pr.line": "a line",
  "forge.pr.reviewers": "reviewers",
  "forge.pr.ready": "a pull request",
  tabs: "tabs",
  panes: "a pane",
  toolkit: "the toolkit",
  windows: "windows",
  terminals: "a terminal",
  inbox: "the Inbox",
  "inbox.mark": "the Inbox",
  extensions: "extensions",
  engines: "agent programs",
  storage: "storage",
  git: "Git settings",
  devices: "your computers",
  server: "Misty's server",
  health: "the health of this computer",
  hub: "the Hub",
  mcp: "an MCP server",
  cache: "the cache",
  "spaces.create": "a Space",
  "spaces.leave": "a Space",
  "spaces.bans": "bans",
  "spaces.invites": "invitations",
  "spaces.invite": "an invitation",
  "spaces.invite.links": "invite links",
  "spaces.invite.link": "an invite link",
  "spaces.join.requests": "join requests",
  "spaces.join.request": "a join request",
  "spaces.pins": "pinned messages",
  "spaces.threads": "threads",
  "spaces.posts": "forum posts",
  "spaces.read.all": "every channel",
  "spaces.poll": "a poll",
  "spaces.events": "events",
  "spaces.event": "an event",
  "spaces.emoji": "custom emoji",
  "spaces.stickers": "stickers",
  "spaces.audit.log": "a Space's audit log",
  "spaces.analytics": "a Space's activity",
  "spaces.automod": "moderation rules",
  "spaces.welcome": "a Space's welcome",
  "spaces.onboarding": "a Space's onboarding",
  "spaces.role": "a role",
  "spaces.role.order": "roles",
  "spaces.channel": "a channel",
  "spaces.channel.links": "channel links",
  "spaces.channel.link": "a channel link",
  "spaces.shared": "files sent in a channel",
  "me.status": "your status",
  "me.saved": "saved messages",
  "me.scheduled": "scheduled messages",
  "me.scheduled.now": "a scheduled message",
  "me.reminders": "message reminders",
  "me.reminder": "a message reminder",
  "me.unread": "unread channels",
  "me.waiting": "what waits for you",
  "me.notifications": "your notification settings",
  me: "your messages",
  "teams.member": "a team member",
  "teams.cycle": "a cycle",
  "teams.project.update": "a project update",
  "teams.project": "a project update",
  "teams.comment": "a task comment",
  "teams.favorites": "task favorites",
  "teams.inbox": "task notifications",
  "teams.label": "task labels",
  "teams.resources": "task resources",
  "teams.resource": "a task resource",
  "teams.views": "task views",
  "teams.view": "a task view",
  "teams.task": "a task",
  "teams.task.history": "earlier texts of a task",
  "library.comments": "comments",
  "calendar.settings": "calendar settings",
  "bots.job": "a Bot's job",
  "bots.job.history": "Bot jobs",
  "bots.groups": "Bot groups",
  "bots.group": "a Bot group",
  usage: "usage limits",
  worktree: "finished worktrees",
  "build.thread": "a thread",
  "app.space": "the Space",
  "spaces.voice.status": "what a voice channel is about",
  "albums.out": "an album",
  "app.where": "where you are",
  "device.apps": "apps on a simulator",
  "device.logs": "logs of a simulator",
  "browser.pages": "web pages",
  "browser.console": "a page's console",
  "browser.network": "a page's requests",
  "browser.cookies": "cookies",
  "browser.storage": "a page's storage",
};

const uiSubject = (words: string[]) => {
  const key = words.join(".");
  return Object.hasOwn(uiSubjects, key) ? uiSubjects[key]! : "";
};

const plainWords = (text: string) => text.replace(/[_.-]+/g, " ").trim();

const serverPrefixes = /^(claude_ai_|plugin_[a-z0-9-]+_)/i;

function serverName(server: string) {
  const words = plainWords(server.replace(serverPrefixes, ""));
  return words.replace(/\b\w/g, (letter) => letter.toUpperCase());
}

type Fields = Record<string, unknown>;

const fieldsOf = (args: unknown): Fields =>
  args && typeof args === "object" && !Array.isArray(args) ? (args as Fields) : {};

function firstText(fields: Fields, keys: readonly string[]): string {
  for (const key of keys) {
    const value = fields[key];
    const text = Array.isArray(value) ? value.find((each) => typeof each === "string") : value;
    if (typeof text === "string" && text.trim()) return text.trim().split("\n", 1)[0]!;
  }
  return "";
}

const fileKeys = [
  "file_path",
  "filePath",
  "path",
  "notebook_path",
  "target_file",
  "absolute_path",
  "relative_path",
  "file",
  "filename",
  "paths",
];

/** The file a step's arguments name. */
export const pathOf = (args: unknown): string | undefined =>
  firstText(fieldsOf(args), fileKeys) || undefined;

const lastFolder = (path: string) =>
  path.split(/[\\/]/).findLast((part) => part && part !== ".") ?? "";

/** An address as people read it: its site and page, without the scheme or its query. */
function plainAddress(url: string): string {
  const [, rest = url] = /^[a-z]+:\/\/(?:www\.)?(.*)$/i.exec(url) ?? [];
  return rest.replace(/[?#].*$/, "").replace(/\/$/, "");
}

export interface ToolSubject {
  text: string;
  /** It is a file's path, so a row can show the name apart from its folder. */
  path?: boolean;
}

const searched = (fields: Fields): string => {
  const query = firstText(fields, ["pattern", "query", "q", "regex", "searchTerm", "search_term"]);
  const glob = firstText(fields, ["glob", "glob_pattern", "globPattern", "include"]);
  const place = lastFolder(
    firstText(fields, ["path", "dir_path", "target_directory", "directory", "cwd"]),
  );
  const what = query || glob;
  return what && place ? `${what} in ${place}` : what;
};

/** What a step asked, as its question alone without what led up to it. */
const askedQuestion = (fields: Fields) => {
  const first = Array.isArray(fields.questions) ? fieldsOf(fields.questions[0]) : fields;
  const text = firstText(first, ["question", "prompt", "header"]);
  return /(?:^|[.!?:]\s+)([^.!?]+\?)$/.exec(text)?.[1] ?? text;
};

/** Going to a folder first, which says nothing about what a command does. */
const intoFolder = /^cd\s+(?:"[^"]*"|'[^']*'|\S+)\s*&&\s*(?=\S)/;

/** The file a patch in the arguments changes first. */
const patchedFile = (fields: Fields) =>
  [fields.patch, fields.patchText, fields.input]
    .flatMap((patch) =>
      typeof patch === "string"
        ? (/^\*\*\* (?:Add|Update|Delete) File: (.+)$/m.exec(patch)?.[1] ?? [])
        : [],
    )[0]
    ?.trim();

/** What an engine's own tool acted on, as its arguments say. */
function engineSubject(name: string, kind: ToolKind, args: unknown): ToolSubject | null {
  const fields = fieldsOf(args);
  const said = (text: string): ToolSubject | null => (text ? { text } : null);
  switch (kind) {
    case "command": {
      const lines = (commandOf(args)?.command ?? "").split("\n").map((line) => line.trim());
      const command = lines.find((line) => line && !line.startsWith("#")) ?? lines[0] ?? "";
      return said(command.replace(intoFolder, ""));
    }
    case "read":
    case "edit": {
      const path = pathOf(args) ?? patchedFile(fields);
      return path ? { text: path, path: true } : null;
    }
    case "search": {
      if (engineTool(name)?.[1] !== list) return said(searched(fields));
      const folder = firstText(fields, ["path", "dir_path", "target_directory", "directory"]);
      return said(folder && folder !== "." ? lastFolder(folder) : "");
    }
    case "web":
      return said(
        firstText(fields, ["query", "q", "search_term"]) ||
          plainAddress(firstText(fields, ["url", "urls", "uri"])) ||
          firstText(fields, ["prompt"]),
      );
    case "agent":
      return said(firstText(fields, ["description", "name", "prompt", "message"]));
    case "skill":
      return said(firstText(fields, ["skill", "name"]).replace(/^.+$/, "the $& skill"));
    case "question":
      return said(askedQuestion(fields));
    default:
      return said(plainQuery(name, fields));
  }
}

const plainQuery = (name: string, fields: Fields) =>
  engineTool(name) && /^tool[\s_-]*search$/i.test(name)
    ? loadedTools(firstText(fields, ["query"]))
    : "";

/** Which tools an agent looked up, by name. */
export function loadedTools(query: string): string {
  if (!query) return "";
  const select = /^select:(.*)$/i.exec(query.trim());
  if (!select) return `tools for ${plainToolNames(query)}`;
  const names = select[1]!
    .split(",")
    .map((each) => plainToolNames(each.trim()))
    .filter(Boolean);
  return names.length ? `${names.join(", ")} ${names.length === 1 ? "tool" : "tools"}` : "";
}

function shortToolName(server: string, tool: string): string {
  if (server !== "misty") return `${serverName(server)} ${plainWords(tool)}`;
  return plainWords(tool.replace(/^misty_/, ""));
}

export const plainToolNames = (text: string) =>
  text.replace(/mcp__([\w.-]+?)__([\w.-]+)/g, (_, server: string, tool: string) =>
    shortToolName(server, tool),
  );

/** What another tool acted on. Only fields that name a thing, never one that could hold what a person wrote. */
function namedSubject(args: unknown): ToolSubject | null {
  const fields = fieldsOf(args);
  const url = plainAddress(firstText(fields, ["url", "uri"]));
  const query = firstText(fields, ["query", "q", "pattern"]);
  const path = pathOf(args);
  if (url) return { text: url };
  if (query) return { text: query };
  if (path && path !== ".") return { text: path, path: true };
  const text = firstText(fields, ["targetPath", "title", "name", "label"]);
  return text ? { text } : null;
}

/** A tool of Misty's own or of a connector, told by where it lives and what it is called there. */
function placed(name: string): { server: string; tool: string } | null {
  const mcp = /^mcp__(.+?)__(.+)$/.exec(name);
  return mcp ? { server: mcp[1]!, tool: mcp[2]! } : null;
}

/** The connector a tool belongs to, by name. None for an engine's own tools and Misty's. */
export function connectorOf(name: string): string {
  const place = placed(name);
  return place && place.server !== "misty" ? serverName(place.server) : "";
}

export const isEngineTool = (name: string) => Boolean(engineTool(name));

/** The part of a Misty tool's name that says what it does, which it is given as an action ("files", "read"). */
function wholeName(name: string, args: unknown): string {
  const place = placed(name);
  const own = place?.server === "misty" ? place.tool : place ? "" : name;
  const { action } = fieldsOf(args);
  if (!own || typeof action !== "string" || !/^[a-z][a-z_]*$/.test(action)) return own || name;
  return `${own}.${action}`;
}

/** The commands of `misty` with a word of their own, and what the word after them is. */
const shortCommands: Record<string, [action: string, field?: string]> = {
  open: ["browser.open", "url"],
  search: ["browser.search", "query"],
  read: ["browser.read"],
  look: ["browser.look"],
  find: ["browser.find", "query"],
  click: ["browser.click"],
  type: ["browser.type"],
  scroll: ["browser.scroll"],
  screenshot: ["browser.screenshot"],
  close: ["browser.close"],
  go: ["app.open", "name"],
  notify: ["app.notify"],
  tasks: ["projects.task.list"],
  spaces: ["spaces.list"],
  recall: ["memory.recall", "query"],
  remember: ["memory.save"],
  help: ["misty.help"],
};

/** Misty is one tool that takes commands. A step is told as what its first command does, never with what was written. */
function spelledOut(name: string, args: unknown): [name: string, args: unknown] {
  const place = placed(name);
  const { run } = fieldsOf(args);
  if (place?.server !== "misty" || place.tool !== "misty" || typeof run !== "string")
    return [name, args];
  const words = [...run.matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map(
    ([, double, single, bare]) => double ?? single ?? bare ?? "",
  );
  if (words[0] === "misty") words.shift();
  const [first = "", second = ""] = words;
  const plain = /^[a-z][a-z_-]*$/.test(second) ? second.replace(/-/g, "_") : "";
  if (first === "task" && plain) return [`mcp__misty__projects.task.${plain}`, null];
  const short = Object.hasOwn(shortCommands, first) ? shortCommands[first] : undefined;
  if (short && !(first === "spaces" && plain))
    return [`mcp__misty__${short[0]}`, short[1] ? { [short[1]]: second } : null];
  return [/^[a-z]+$/.test(first) && plain ? `mcp__misty__${first}.${plain}` : name, null];
}

interface ToolWords {
  verb: string;
  subject: string;
  /** The subject is a file's path. */
  path?: boolean;
  /** The subject came from the call itself, not from the tool's name. */
  named?: boolean;
}

export function toolParts(called: string, running: boolean, given?: unknown): ToolWords {
  const [name, args] = spelledOut(called, given);
  const say = (verb: Verb) => verb[running ? 0 : 1];
  const engine = engineTool(name);
  if (engine) {
    const [kind, verb, subject] = engine;
    const own = engineSubject(name, kind, args);
    return own
      ? { verb: say(verb), subject: own.text, path: own.path, named: true }
      : { verb: say(verb), subject };
  }
  const place = placed(name);
  const whole = wholeName(name, args);
  if (place && place.server !== "misty") return inPlace(place, running, args);
  if (/finish[._]task$|^agent[._]finish$/.test(whole))
    return { verb: running ? "Wrapping up" : "Wrapped up", subject: "" };
  if (/^agent[._]tool[._](use|load)$/.test(whole))
    return { verb: running ? "Getting" : "Got", subject: "more tools" };
  if (/^log[._]work[._]checklist$/.test(whole)) return { verb: say(update), subject: "checklist" };
  if (whole === "misty.help")
    return { verb: running ? "Looking up" : "Looked up", subject: "Misty's commands" };
  const parts = whole
    .replace(/^misty[._]/, "")
    .split(/[._]/)
    .filter(Boolean);
  const verbIndex = parts.findLastIndex((part) => Object.hasOwn(verbs, part));
  const verb: Verb = verbIndex < 0 ? ["Using", "Used"] : verbs[parts[verbIndex]!]!;
  const own = /^command[._]/.test(whole)
    ? engineSubject(name, "command", args)
    : namedSubject(args);
  if (own) return { verb: say(verb), subject: own.text, path: own.path, named: true };
  const rest = parts.filter((_, index) => index !== verbIndex);
  const subject = uiSubject(parts) || uiSubject(rest) || rest.join(" ");
  return { verb: say(verb), subject: subject || (verbIndex < 0 ? "a tool" : "") };
}

function inPlace(
  { server, tool }: { server: string; tool: string },
  running: boolean,
  args: unknown,
): ToolWords {
  const place = serverName(server);
  const parts = plainWords(tool)
    .split(" ")
    .filter((part) => part && part.toLowerCase() !== place.toLowerCase());
  const verbIndex = parts.findIndex((part) => Object.hasOwn(verbs, part));
  const [ing, ed]: Verb = verbIndex < 0 ? ["Using", "Used"] : verbs[parts[verbIndex]!]!;
  const command = fieldsOf(args).command;
  const own = typeof command === "string" ? plainWords(command) : namedSubject(args)?.text;
  const rest = parts.filter((_, index) => index !== verbIndex).join(" ");
  const what = own || rest || (verbIndex < 0 ? "a tool" : "");
  return {
    verb: running ? ing : ed,
    subject: what ? `${what} in ${place}` : `in ${place}`,
    named: Boolean(own),
  };
}

export function toolLabel(name: string, running: boolean, args?: unknown): string {
  const { verb, subject } = toolParts(name, running, args);
  return subject ? `${verb} ${subject}` : verb;
}

const kindWords: Array<[ToolKind, RegExp]> = [
  ["finish", /finish[._]task$|^agent[._]finish$/],
  ["command", /^command[._]|terminal|[._]run$|^run[._]/],
  ["tasks", /checklist|[._]plan$|^plan[._]|^projects[._]task_(?!list|get|search|delete)/],
  ["agent", /subagent|sub_agent|delegate/],
  ["browser", /browser|(^|[._])screen[._]|[._](click|type|navigate|screenshot)$/],
  ["web", /web[._]?(search|fetch)|[._]fetch$|^fetch[._]/],
  ["delete", /(^|[._])(delete|remove|trash)($|[._])/],
  ["edit", /(^|[._])(create|add|save|write|update|edit|rename|move)($|[._])/],
  ["search", /(^|[._])(search|find|query|list|glob|grep)($|[._])/],
  ["read", /(^|[._])(read|get|open|look|inspect)($|[._])/],
  ["send", /(^|[._])(send|invite)($|[._])/],
];

export function toolKind(called: string, given?: unknown): ToolKind {
  const [name, args] = spelledOut(called, given);
  const engine = engineTool(name) ?? titledTool(name);
  if (engine) return engine[0];
  const plain = wholeName(name, args)
    .replace(/^misty[._]/, "")
    .replace(/^mcp__/, "")
    .replace(/__/g, ".")
    .toLowerCase();
  return kindWords.find(([, pattern]) => pattern.test(plain))?.[0] ?? "other";
}

/** A path from the project's own folder, when it is inside it. */
export function projectPath(path: string, folder?: string): string {
  const plain = (text: string) => text.replace(/\\/g, "/").replace(/^\/private(?=\/)/, "");
  const whole = plain(path);
  const base = folder ? plain(folder).replace(/\/+$/, "") : "";
  if (base && whole.startsWith(`${base}/`)) return whole.slice(base.length + 1);
  return whole.replace(/^(?:\.\/)+/, "");
}

/** A path short enough for a row: a file inside the project with its last two folders, any other with its last one. */
export function shortPath(path: string, folder?: string): string {
  const inside = projectPath(path, folder);
  const outside = /^(?:\/|~|[a-z]:\/)/i.test(inside);
  return inside
    .split("/")
    .filter(Boolean)
    .slice(outside ? -2 : -3)
    .join("/");
}
