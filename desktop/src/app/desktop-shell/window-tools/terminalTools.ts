import {
  openLinkedTerminal,
  readResourceSessions,
  terminalAPI,
  useSidePanel,
  type TerminalNow,
} from "@features/agents";
import { getBuildThreadsState, type BuildThread } from "@features/build/buildThreads";
import {
  dropWorkspaceShell,
  readWorkspaceShells,
  renameWorkspaceShell,
  selectWorkspaceShell,
  showWorkspaceShell,
} from "@features/build/workspaces/workspaceTerminals";
import { hostOf } from "@misty/core/project/remoteFolder";
import { showThread, text, threadInFront, threadOf } from "./askedChat";
import { asksSecret, linesAfter, linesOf, readAt, rememberRead } from "./terminalReading";
import type { Here, WindowTools } from "./windowTools";

const MOST_TITLE = 80;
const MOST_WRITTEN = 20_000;
const USUAL_TITLE = "Terminal";

const KEYS: Record<string, string> = {
  "ctrl+c": "\x03",
  "ctrl+d": "\x04",
  "ctrl+z": "\x1a",
  escape: "\x1b",
  tab: "\t",
  up: "\x1b[A",
  down: "\x1b[B",
  right: "\x1b[C",
  left: "\x1b[D",
};

const HIDDEN =
  "This terminal asks for a password or a code. Only its owner types that, and it can't be read or written until then. Wait with terminals_wait.";

/** A terminal of this computer and account. Nobody else's are on the list. */
async function terminalAt(value: unknown, { buildScope }: Here) {
  const id = text(value);
  const terminal = (await readResourceSessions(buildScope)).find((item) => item.id === id);
  if (!terminal) throw new Error(`No terminal "${id}" is open. Ask terminals_list again.`);
  return terminal;
}

/** The chats that have a terminal beside them. */
async function chatsWith(id: string, scope: string): Promise<BuildThread[]> {
  const found: BuildThread[] = [];
  for (const thread of getBuildThreadsState(scope).threads)
    if ((await readWorkspaceShells(scope, thread.id)).some((shell) => shell.id === id))
      found.push(thread);
  return found;
}

/** The chat to show a terminal in: the one in front, else the one that asks, else the first that has it. */
async function chatFor(terminal: { id: string; folder: string }, here: Here): Promise<BuildThread> {
  const { threads } = getBuildThreadsState(here.buildScope);
  const open = threads.filter((thread) => !thread.archived);
  const having = (await chatsWith(terminal.id, here.buildScope)).filter((item) => !item.archived);
  const fitting = having.length
    ? having
    : open.filter((thread) => terminal.folder && thread.checkoutPath === terminal.folder);
  const front = threadInFront(here.buildScope);
  const asking = await threadOf({}, here).catch(() => undefined);
  const thread =
    fitting.find(({ id }) => id === front?.id) ??
    fitting.find(({ id }) => id === asking?.id) ??
    fitting[0];
  if (!thread)
    throw new Error(
      "No chat of Build works in the folder of that terminal, so it has no place to show.",
    );
  return thread;
}

function titleFrom(value: unknown): string {
  const title = text(value).replace(/\s+/g, " ");
  if (title.length > MOST_TITLE)
    throw new Error(`A terminal's title has ${MOST_TITLE} characters at most.`);
  return title;
}

/** What is typed: text and line breaks. Control keys go in `key`, so none hide in the text. */
function typed(value: unknown): string {
  const words = typeof value === "string" ? value : "";
  if (words.length > MOST_WRITTEN)
    throw new Error("That is too much to type at once. Write it to a file and use the file.");
  return [...words.replace(/\r\n?/g, "\n")]
    .filter((char) => /[\n\t]/.test(char) || (char >= " " && !(char >= "\x7f" && char <= "\x9f")))
    .join("")
    .replaceAll("\n", "\r");
}

/** Opens a terminal beside a chat, in its folder or the one given. */
export async function openTerminal(
  thread: BuildThread,
  here: Here,
  {
    title,
    command,
    show,
    folder,
  }: { title?: unknown; command?: unknown; show: boolean; folder?: string },
) {
  const scope = here.buildScope;
  const where = folder ?? thread.checkoutPath;
  if (!where || thread.remoteOnly || hostOf(where) !== "local")
    throw new Error(
      "That chat's folder is on another computer. Agents open terminals on this one only.",
    );
  const name = titleFrom(title);
  const line = typed(command).replace(/\r+$/, "");
  const id = await openLinkedTerminal(scope, where, () => !here.cancelled());
  if (!id) throw new Error("No terminal was opened. Try again.");
  if (name) await terminalAPI.label(scope, id, name);
  showWorkspaceShell(scope, thread.id, { id, title: name || USUAL_TITLE, folder: where }, !show);
  if (show) {
    showThread(thread, scope);
    useSidePanel.getState().open("terminal");
  } else if (threadInFront(scope)?.id === thread.id) useSidePanel.getState().add("terminal");
  if (line) await terminalAPI.write(id, `${line}\r`);
  return { terminalId: id, threadId: thread.id, folder: where, inFront: show };
}

interface Look {
  lines: string[];
  now: TerminalNow;
  hidden: boolean;
}

async function look(id: string, { buildScope }: Here): Promise<Look> {
  const lines = linesOf(await terminalAPI.scrollback(buildScope, id));
  const now = await terminalAPI.now(buildScope, id);
  return { lines, now, hidden: now.hidesInput === true || asksSecret(lines) };
}

async function readable(id: string, here: Here): Promise<Look> {
  const seen = await look(id, here);
  if (seen.hidden) throw new Error(HIDDEN);
  return seen;
}

/** Another agent's work in a terminal is for that agent and its owner. */
function mustBeFree({ agent }: TerminalNow) {
  if (agent)
    throw new Error(
      `An agent (${agent}) works in this terminal. Leave it to its owner, or open another with terminals_create.`,
    );
}

const WAIT_USUALLY = 30_000;
const WAIT_MOST = 120_000;
const LOOK_EVERY = 400;
const QUIET_FOR = 2_000;
const LAST_LINES = 20;

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

async function waitFor(id: string, input: Record<string, unknown>, here: Here) {
  const until = text(input.until) || "exit";
  const words = text(input.query);
  if (until === "text" && !words) throw new Error("Say which words to wait for with query.");
  const asked = typeof input.timeoutMs === "number" ? input.timeoutMs : WAIT_USUALLY;
  const over = Date.now() + Math.min(asked, WAIT_MOST);
  const cursor = text(input.cursor);
  let start = cursor ? readAt(id, cursor) : undefined;
  let before: string | undefined;
  let changedAt = Date.now();
  let looksAtPrompt = 0;
  for (;;) {
    if (here.cancelled()) throw new Error("Nobody waits for this anymore.");
    let seen: Look;
    try {
      seen = await look(id, here);
    } catch (error) {
      const open = await readResourceSessions(here.buildScope);
      if (open.some((item) => item.id === id)) throw error;
      return { done: until === "exit", reason: "The terminal closed." };
    }
    const { lines, now, hidden } = seen;
    if (hidden) return { done: false, reason: HIDDEN };
    const answer = (done: boolean, reason: string) => ({
      done,
      reason,
      running: now.program,
      text: lines.slice(-LAST_LINES).join("\n"),
      next: rememberRead(id, lines),
    });
    start ??= lines;
    const whole = lines.join("\n");
    if (whole !== before) changedAt = Date.now();
    before = whole;
    // A command typed a moment ago may not have started, so the prompt counts from the second look.
    looksAtPrompt = now.busy ? 0 : looksAtPrompt + 1;
    if (until === "text" && (linesAfter(start, lines) ?? lines).join("\n").includes(words))
      return answer(true, "The words appeared.");
    if (until === "exit" && looksAtPrompt > 1) return answer(true, "Nothing runs in it now.");
    if (until === "idle" && Date.now() - changedAt >= QUIET_FOR)
      return answer(true, "It wrote nothing for 2 seconds.");
    if (Date.now() >= over) return answer(false, "The time was up first.");
    await pause(LOOK_EVERY);
  }
}

export const terminalTools = {
  "terminals.list": async (input, here) => {
    const scope = here.buildScope;
    const thread = text(input.threadId) ? await threadOf(input, here) : undefined;
    const terminals = await Promise.all(
      (await readResourceSessions(scope)).map(async ({ id, label, folder }) => {
        const chats = await chatsWith(id, scope);
        const now = await terminalAPI.now(scope, id).catch(() => undefined);
        const named = chats[0] && (await readWorkspaceShells(scope, chats[0].id));
        const title = named?.find((shell) => shell.id === id)?.title;
        return {
          terminalId: id,
          title: title && title !== USUAL_TITLE ? title : label,
          folder,
          threadIds: chats.map((chat) => chat.id),
          running: now?.program ?? null,
          agent: now?.agent ?? null,
          ...(now?.hidesInput ? { asksForPassword: true } : {}),
        };
      }),
    );
    return {
      terminals: thread
        ? terminals.filter(
            ({ threadIds, folder }) =>
              threadIds.includes(thread.id) || (folder && folder === thread.checkoutPath),
          )
        : terminals,
    };
  },

  "terminals.create": async (input, here) =>
    openTerminal(await threadOf(input, here), here, {
      title: input.title,
      command: input.command,
      show: input.show === true,
    }),

  "terminals.show": async (input, here) => {
    const terminal = await terminalAt(input.terminalId, here);
    const thread = await chatFor(terminal, here);
    const shells = await readWorkspaceShells(here.buildScope, thread.id);
    if (shells.some(({ id }) => id === terminal.id))
      selectWorkspaceShell(here.buildScope, thread.id, terminal.id);
    else
      showWorkspaceShell(here.buildScope, thread.id, {
        id: terminal.id,
        title: terminal.label || USUAL_TITLE,
        folder: terminal.folder,
      });
    showThread(thread, here.buildScope);
    useSidePanel.getState().open("terminal");
    return { terminalId: terminal.id, threadId: thread.id, inFront: true };
  },

  "terminals.read": async (input, here) => {
    const { id } = await terminalAt(input.terminalId, here);
    const { lines } = await readable(id, here);
    const limit = typeof input.limit === "number" ? input.limit : 120;
    const cursor = text(input.cursor);
    const before = cursor ? readAt(id, cursor) : undefined;
    const after = before && linesAfter(before, lines);
    const wanted = after ?? lines;
    return {
      terminalId: id,
      text: wanted.slice(-limit).join("\n"),
      ...(wanted.length > limit ? { olderLines: wanted.length - limit } : {}),
      ...(cursor && !after
        ? { note: "The screen changed too much since that read, so these are its last lines." }
        : {}),
      next: rememberRead(id, lines),
    };
  },

  "terminals.send": async (input, here) => {
    const { id } = await terminalAt(input.terminalId, here);
    const key = text(input.key);
    const data = `${typed(input.text)}${input.enter === true ? "\r" : ""}${KEYS[key] ?? ""}`;
    if (!data) throw new Error("Say what to write with text, enter or key.");
    const { lines, now } = await readable(id, here);
    mustBeFree(now);
    await terminalAPI.write(id, data);
    return { sent: true, next: rememberRead(id, lines) };
  },

  "terminals.wait": async (input, here) => {
    const { id } = await terminalAt(input.terminalId, here);
    return { terminalId: id, ...(await waitFor(id, input, here)) };
  },

  "terminals.rename": async (input, here) => {
    const { id } = await terminalAt(input.terminalId, here);
    const title = titleFrom(input.title);
    await terminalAPI.label(here.buildScope, id, title);
    for (const thread of await chatsWith(id, here.buildScope))
      renameWorkspaceShell(here.buildScope, thread.id, id, title || USUAL_TITLE);
    return { terminalId: id, title: title || USUAL_TITLE };
  },

  "terminals.split": async (input, here) => {
    const terminal = await terminalAt(input.terminalId, here);
    const thread = await chatFor(terminal, here);
    return openTerminal(thread, here, {
      title: input.title,
      command: input.command,
      show: input.show === true,
      folder: terminal.folder || undefined,
    });
  },

  "terminals.close": async (input, here) => {
    const scope = here.buildScope;
    const { id, label } = await terminalAt(input.terminalId, here);
    const now = await terminalAPI.now(scope, id);
    mustBeFree(now);
    if (now.busy && input.force !== true)
      throw new Error(
        `${now.program ?? "Something"} still runs in it. Stop it with terminals_send and the key ctrl+c, or close it with force true.`,
      );
    await terminalAPI.close(id);
    for (const thread of await chatsWith(id, scope)) {
      dropWorkspaceShell(scope, thread.id, id);
      const left = await readWorkspaceShells(scope, thread.id);
      if (!left.length && threadInFront(scope)?.id === thread.id)
        useSidePanel.getState().close("terminal");
    }
    return { closed: label };
  },
} satisfies WindowTools;
