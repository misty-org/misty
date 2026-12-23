import type { HostStreamHandlers } from "@misty/work/host/host_connection";
import type { HostStreamHandle, HostTerminalInfo, TerminalStreamEvent } from "@misty/work/host/host_types";
import { Refused } from "@misty/work/host/refused";
import { workspaceIds } from "./sample_ids";

// An invented shell that answers like one on a computer does. Nothing here runs anything. Delete this file when the real client lands.

type Shell = { id: string; folder: string; seq: number; wrote: string; line: string; viewers: Set<HostStreamHandlers<TerminalStreamEvent>>; timer?: ReturnType<typeof setTimeout> };
const shells = new Map<string, Shell>();
export const folderOfWorkspace = (workspace: string) => `/Users/sample/code/${Object.entries(workspaceIds).find(([, id]) => id === workspace)?.[0] ?? workspace}`;
/** Only folders a person has worked in with an agent on that computer. */
const allowed = [workspaceIds.storefront, workspaceIds.notes].map(folderOfWorkspace);
const hex = () => Array.from({ length: 32 }, () => Math.floor(Math.random() * 16).toString(16)).join("");
const bytesOf = (text: string) => String.fromCharCode(...new TextEncoder().encode(text));
const prompt = (folder: string) => `\x1b[36m${folder.split("/").at(-1)}\x1b[0m \x1b[35mfix/eu-promo\x1b[0m % `;

function say(shell: Shell, text: string) {
  const bytes = bytesOf(text);
  const event = { event: "output" as const, id: shell.id, terminal_seq: shell.seq, data: btoa(bytes) };
  shell.wrote += bytes;
  shell.seq += bytes.length;
  for (const viewer of shell.viewers) viewer.onData(event);
}
/** Says lines one after another, as a program does, and then asks for the next command. */
function play(shell: Shell, lines: string[], wait = 220) {
  const [next, ...rest] = lines;
  if (next === undefined) {
    shell.timer = undefined;
    return say(shell, prompt(shell.folder));
  }
  say(shell, next);
  shell.timer = setTimeout(() => play(shell, rest, wait), wait);
}
function end(shell: Shell) {
  shells.delete(shell.id);
  for (const viewer of shell.viewers) viewer.onData({ event: "closed", id: shell.id } as TerminalStreamEvent);
}
function perform(shell: Shell, command: string) {
  if (!command) return play(shell, []);
  if (command === "exit") return end(shell);
  if (command === "clear") return play(shell, ["\x1b[2J\x1b[H"], 0);
  if (command === "ls") return play(shell, ["\x1b[1;34mdocs\x1b[0m  \x1b[1;34mnode_modules\x1b[0m  package.json  \x1b[1;34mpublic\x1b[0m  README.md  \x1b[1;34msrc\x1b[0m\r\n"], 0);
  if (command === "pwd") return play(shell, [`${shell.folder}\r\n`], 0);
  if (command.startsWith("git status")) return play(shell, ["On branch \x1b[1mfix/eu-promo\x1b[0m\r\n\r\nChanges not staged for commit:\r\n", "\t\x1b[31mmodified:   src/checkout/promo.ts\x1b[0m\r\n\r\n"], 60);
  if (/^npm (run )?test/.test(command))
    return play(shell, ["\r\n \x1b[1;46m RUN \x1b[0m v4.1\r\n\r\n", ...Array.from({ length: 40 }, (_, at) => ` \x1b[32m✓\x1b[0m src/checkout/case_${at + 1}.test.ts \x1b[2m(${(at * 7) % 11 + 2} tests)\x1b[0m ${(at * 13) % 40}ms\r\n`), "\r\n \x1b[2mTests\x1b[0m  \x1b[1;32m268 passed\x1b[0m (268)\r\n"], 45);
  return play(shell, [`zsh: command not found: ${command.split(" ", 1)[0]}\r\n`], 0);
}
function hear(shell: Shell, data: string) {
  for (const letter of data) {
    if (letter === "\x03") {
      clearTimeout(shell.timer);
      shell.timer = undefined;
      shell.line = "";
      say(shell, "^C\r\n");
      say(shell, prompt(shell.folder));
    } else if (shell.timer) continue;
    else if (letter === "\r") {
      const command = shell.line.trim();
      shell.line = "";
      say(shell, "\r\n");
      perform(shell, command);
    } else if (letter === "\x7f") {
      if (shell.line) say(shell, "\b \b");
      shell.line = shell.line.slice(0, -1);
    } else if (letter >= " ") {
      shell.line += letter;
      say(shell, letter);
    }
  }
}
const find = (id: unknown) => {
  const shell = shells.get(String(id));
  if (!shell) throw new Refused("That terminal or folder isn't available to this device.", "denied");
  return shell;
};
const infoOf = ({ id, folder, seq }: Shell): HostTerminalInfo => ({ id, folder, seq, running: true });

export const terminalSamples: Record<string, (args: Record<string, unknown>) => unknown> = {
  "terminal.list": () => ({ scope: "personal", folders: allowed, terminals: [...shells.values()].map(infoOf) }),
  "terminal.open": ({ folder }) => {
    if (!allowed.includes(String(folder))) throw new Refused("That terminal or folder isn't available to this device.", "denied");
    const shell: Shell = { id: `paired-${hex()}-${hex()}`, folder: String(folder), seq: 0, wrote: "", line: "", viewers: new Set() };
    shells.set(shell.id, shell);
    say(shell, `Last login: Tue Dec 22 on ttys004\r\n${prompt(shell.folder)}`);
    return { ...infoOf(shell), created: true };
  },
  "terminal.input": ({ id, data }) => {
    hear(find(id), String(data));
    return { written: String(data).length };
  },
  "terminal.resize": ({ id }) => (find(id), { ok: true }),
  "terminal.close": ({ id }) => {
    end(find(id));
    return { ok: true };
  },
};

export async function sampleStream(op: string, args: Record<string, unknown>, handlers: HostStreamHandlers<TerminalStreamEvent>): Promise<HostStreamHandle<HostTerminalInfo>> {
  if (op !== "terminal.attach") throw new Error("The samples have no other streams yet.");
  const shell = find(args.id);
  shell.viewers.add(handlers);
  setTimeout(() => shell.viewers.has(handlers) && handlers.onData({ event: "snapshot", id: shell.id, terminal_seq: shell.seq, data: btoa(shell.wrote) }), 100);
  return { initial: infoOf(shell), close: () => void shell.viewers.delete(handlers) } as HostStreamHandle<HostTerminalInfo>;
}
