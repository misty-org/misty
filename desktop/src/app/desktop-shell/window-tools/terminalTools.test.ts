import { beforeEach, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  text: "$",
  now: { busy: false, program: null, agent: null, hidesInput: false } as Record<string, unknown>,
  shells: {} as Record<string, { id: string; title: string; folder: string }[]>,
  front: "chat" as string | undefined,
  write: vi.fn(async () => undefined),
  close: vi.fn(async () => undefined),
  label: vi.fn(async () => undefined),
  launch: vi.fn(async () => "mode-terminal-new"),
  show: vi.fn(),
  drop: vi.fn(),
  rename: vi.fn(),
  showThread: vi.fn(),
  panel: { open: vi.fn(), add: vi.fn(), close: vi.fn() },
}));
const chat = { id: "chat", title: "Shop", checkoutPath: "/shop" };

vi.mock("@features/agents", () => ({
  openLinkedTerminal: host.launch,
  readResourceSessions: async () => [
    { id: "mode-terminal-1", folder: "/shop", label: "Shell", agent: null, state: "idle" },
  ],
  terminalAPI: {
    write: host.write,
    close: host.close,
    label: host.label,
    now: async () => host.now,
    scrollback: async () => host.text,
  },
  useSidePanel: { getState: () => host.panel },
}));
vi.mock("@features/build/buildThreads", () => ({
  getBuildThreadsState: () => ({ threads: [chat] }),
}));
vi.mock("@features/build/workspaces/workspaceTerminals", () => ({
  readWorkspaceShells: async (_scope: string, id: string) => host.shells[id] ?? [],
  showWorkspaceShell: host.show,
  selectWorkspaceShell: vi.fn(),
  renameWorkspaceShell: host.rename,
  dropWorkspaceShell: (scope: string, id: string, shell: string) => {
    host.drop(scope, id, shell);
    host.shells[id] = (host.shells[id] ?? []).filter((item) => item.id !== shell);
  },
}));
vi.mock("./askedChat", () => ({
  text: (value: unknown) => (typeof value === "string" ? value.trim() : ""),
  threadOf: async () => chat,
  threadInFront: () => (host.front === chat.id ? chat : undefined),
  showThread: host.showThread,
}));

import { terminalTools } from "./terminalTools";

const here = { spaceId: undefined, buildScope: "s", runId: "r", cancelled: () => false };
const terminalId = "mode-terminal-1";

beforeEach(() => {
  vi.clearAllMocks();
  host.text = "$";
  host.now = { busy: false, program: null, agent: null, hidesInput: false };
  host.shells = { chat: [{ id: terminalId, title: "Terminal", folder: "/shop" }] };
  host.front = "chat";
});

it("opens a terminal behind what its owner looks at, and runs the command", async () => {
  const opened = await terminalTools["terminals.create"](
    { title: "Dev", command: "npm run dev\n" },
    here,
  );
  expect(opened).toMatchObject({ terminalId: "mode-terminal-new", inFront: false });
  const shell = { id: "mode-terminal-new", title: "Dev", folder: "/shop" };
  expect(host.show).toHaveBeenCalledWith("s", "chat", shell, true);
  expect(host.write).toHaveBeenCalledWith("mode-terminal-new", "npm run dev\r");
  expect(host.panel.add).toHaveBeenCalledWith("terminal");
  expect(host.panel.open).not.toHaveBeenCalled();
  expect(host.showThread).not.toHaveBeenCalled();

  await terminalTools["terminals.create"]({ show: true }, here);
  expect(host.showThread).toHaveBeenCalled();
  expect(host.panel.open).toHaveBeenCalledWith("terminal");
});

it("reads only what came since, and writes text without hidden keys", async () => {
  const { next } = await terminalTools["terminals.send"](
    { terminalId, text: "ls\x1b\x9b", enter: true },
    here,
  );
  expect(host.write).toHaveBeenCalledWith(terminalId, "ls\r");
  host.text = "$ ls\nnotes.md\n$";
  const read = await terminalTools["terminals.read"]({ terminalId, cursor: next }, here);
  expect(read.text).toBe("$ ls\nnotes.md\n$");
  const again = await terminalTools["terminals.read"]({ terminalId, cursor: read.next }, here);
  expect(again.text).toBe("");
  await terminalTools["terminals.send"]({ terminalId, key: "ctrl+c" }, here);
  expect(host.write).toHaveBeenLastCalledWith(terminalId, "\x03");
});

it("neither reads nor writes while a password is asked for", async () => {
  const refused = async () => {
    for (const name of ["terminals.read", "terminals.send"] as const)
      await expect(terminalTools[name]({ terminalId, text: "x" }, here)).rejects.toThrow(
        /password/,
      );
    const waited = await terminalTools["terminals.wait"]({ terminalId }, here);
    expect(waited).toMatchObject({ done: false });
    expect(waited).not.toHaveProperty("text");
  };
  host.now = { ...host.now, busy: true, hidesInput: true };
  await refused();
  host.now = { ...host.now, hidesInput: null };
  host.text = "$ ssh box\nsam@box's password:";
  await refused();
  expect(host.write).not.toHaveBeenCalled();
});

it("leaves another agent's terminal alone, and ends what runs only when told", async () => {
  host.now = { ...host.now, busy: true, program: "claude", agent: "claude" };
  await expect(terminalTools["terminals.send"]({ terminalId, text: "hi" }, here)).rejects.toThrow(
    /agent \(claude\)/,
  );
  const close = terminalTools["terminals.close"];
  await expect(close({ terminalId, force: true }, here)).rejects.toThrow(/agent/);

  host.now = { ...host.now, program: "node", agent: null };
  await expect(close({ terminalId }, here)).rejects.toThrow(/node still runs/);
  expect(host.close).not.toHaveBeenCalled();
  await close({ terminalId, force: true }, here);
  expect(host.close).toHaveBeenCalledWith(terminalId);
  expect(host.drop).toHaveBeenCalledWith("s", "chat", terminalId);
  expect(host.panel.close).toHaveBeenCalledWith("terminal");
});

it("waits for the end, for silence or for words, and no longer than it is told", async () => {
  vi.useFakeTimers();
  try {
    const wait = async (input: Record<string, unknown>, change?: () => void) => {
      const waited = terminalTools["terminals.wait"]({ terminalId, ...input }, here);
      await vi.advanceTimersByTimeAsync(500);
      change?.();
      await vi.advanceTimersByTimeAsync(5_000);
      return waited;
    };
    host.now = { ...host.now, busy: true, program: "node" };
    const ended = await wait({}, () => {
      host.now = { ...host.now, busy: false, program: null };
    });
    expect(ended).toMatchObject({ done: true, running: null });
    host.now = { ...host.now, busy: true, program: "node" };
    expect(await wait({ until: "idle" })).toMatchObject({ done: true });
    const spoke = await wait({ until: "text", query: "ready" }, () => {
      host.text = "$ npm run dev\nready";
    });
    expect(spoke).toMatchObject({ done: true });
    const late = await wait({ until: "text", query: "never", timeoutMs: 2_000 });
    expect(late).toMatchObject({ done: false, running: "node" });
  } finally {
    vi.useRealTimers();
  }
});

it("acts on no terminal it doesn't know", async () => {
  await expect(
    terminalTools["terminals.read"]({ terminalId: "mode-terminal-9" }, here),
  ).rejects.toThrow(/terminals_list/);
});

it("renames a terminal where its tab shows it", async () => {
  await terminalTools["terminals.rename"]({ terminalId, title: "Server" }, here);
  expect(host.label).toHaveBeenCalledWith("s", terminalId, "Server");
  expect(host.rename).toHaveBeenCalledWith("s", "chat", terminalId, "Server");
});
