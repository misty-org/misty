import {
  hostAttachTerminal,
  hostTerminalClose,
  hostTerminalInput,
  hostTerminalResize,
  hostTransport,
  useRemoteDevicesStore,
  type HostStreamHandle,
  type HostTerminalInfo,
  type TerminalStreamEvent,
} from "@/features/account";
import { spaceWindow, useProfileWindowStore } from "@/features/app-windows";
import { agentAccountId, isSignedIn } from "@/features/agents/personal/agent_account";

export type Machine = { id: string; name: string };
export type PairedShell = { machine: Machine; scope: string; id: string; folder: string };
type Inventory = {
  scope: string;
  folders: string[];
  terminals: HostTerminalInfo[];
  herdr?: boolean;
};

const validId = /^tui-paired-[a-f0-9]{32}-(?:herdr-)?[a-f0-9]{32}$/;
export const isPairedHerdr = (id: string) => validId.test(id) && id.includes("-herdr-");
const disconnected =
  "The paired computer disconnected. Reconnect to the same shell when it is online.";
const snapshotChunk = 4096;
const maxSnapshotBytes = 2 * 1024 * 1024;
const maxSnapshotParts = maxSnapshotBytes / snapshotChunk;

// A snapshot is a single ANSI reset. All of its parts refer to the same byte
// position in the live PTY stream, regardless of the size of the replay.
function snapshotReader(interrupt: () => void) {
  let frame: { seq: number; count: number; next: number; data: Uint8Array } | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function clear() {
    clearTimeout(timer);
    timer = undefined;
    frame = undefined;
  }
  function waitForPart() {
    clearTimeout(timer);
    timer = setTimeout(interrupt, 15_000);
  }
  function read(event: Extract<TerminalStreamEvent, { data: string }>) {
    const { terminal_seq: seq, data } = event;
    const part = "part" in event ? event.part : undefined;
    const parts = "parts" in event ? event.parts : undefined;
    const split = part !== undefined || parts !== undefined;
    const limit = split ? snapshotChunk : maxSnapshotBytes;
    if (typeof data !== "string" || data.length > Math.ceil(limit / 3) * 4)
      throw new Error(disconnected);
    const bytes = Uint8Array.from(atob(data), (ch) => ch.charCodeAt(0));
    if (bytes.length > limit) throw new Error(disconnected);
    if (!split) {
      if (frame) throw new Error(disconnected);
      clear();
      return bytes;
    }
    if (
      event.event !== "snapshot" ||
      parts === undefined ||
      !Number.isInteger(parts) ||
      parts < 2 ||
      parts > maxSnapshotParts ||
      part === undefined ||
      part !== (frame?.next ?? 0) ||
      (frame && (frame.count !== parts || frame.seq !== seq)) ||
      !bytes.length ||
      (part < parts - 1 && bytes.length !== snapshotChunk)
    )
      throw new Error(disconnected);
    if (!frame) {
      frame = { seq, count: parts, next: 0, data: new Uint8Array(parts * snapshotChunk) };
    }
    frame.data.set(bytes, part * snapshotChunk);
    if (++frame.next !== parts) {
      // Several simultaneous viewers share the host's send budget. Time out
      // a stalled transfer, without penalizing a large one making progress.
      waitForPart();
      return;
    }
    const full = frame.data.subarray(0, part * snapshotChunk + bytes.length);
    clear();
    return full;
  }
  return { read, clear, waitForPart };
}

export function requireMachine(scope: string, machine: Machine) {
  const { profile, windowId } = useProfileWindowStore.getState();
  const account = agentAccountId();
  const spaceId = spaceWindow().spaceId;
  const personalScope = JSON.stringify([account, profile.id, windowId, null]);
  const globalScope = JSON.stringify([account, profile.id, windowId, "global"]);
  const allowed =
    isSignedIn() && (scope === globalScope || (scope === personalScope && spaceId === null));
  if (!allowed) throw new Error("Return to the original Personal workspace to use this computer.");
  const host = useRemoteDevicesStore.getState().devices.find((row) => row.id === machine.id);
  if (!host?.online || !host.remote_control) throw new Error(disconnected);
}

// Only the signed, scoped inventory can authorize an open. Older hosts return
// an unscoped terminal list, which must not be displayed or used as fallback.
export async function pairedInventory(scope: string, machine: Machine) {
  requireMachine(scope, machine);
  const result = await hostTransport().request<Inventory>(machine.id, "terminal.list", {
    scope: "personal",
  });
  requireMachine(scope, machine);
  if (
    result.scope !== "personal" ||
    !Array.isArray(result.folders) ||
    !Array.isArray(result.terminals)
  )
    throw new Error("Update Misty on that computer to use paired project shells.");
  const folders = result.folders.filter((path) => typeof path === "string" && path.length > 0);
  const shells = result.terminals.flatMap((entry): PairedShell[] =>
    entry.running && entry.folder && validId.test(entry.id) && folders.includes(entry.folder)
      ? [{ machine, scope, id: entry.id, folder: entry.folder }]
      : [],
  );
  return { folders, shells, herdr: result.herdr === true };
}

export async function openPairedShell(
  scope: string,
  machine: Machine,
  folder: string,
  herdr = false,
  grid?: { cols: number; rows: number },
): Promise<PairedShell> {
  requireMachine(scope, machine);
  if (!folder) throw new Error("Choose an active personal project on that computer.");
  // Match compact_args on hosts using serde_json's sorted map. The device
  // proof authenticates the exact JSON bytes, including the order of keys.
  const shell = await hostTransport().request<HostTerminalInfo>(machine.id, "terminal.open", {
    ...(herdr && grid ? { cols: grid.cols } : {}),
    folder,
    ...(herdr ? { kind: "herdr" } : {}),
    ...(herdr && grid ? { rows: grid.rows } : {}),
    scope: "personal",
  });
  requireMachine(scope, machine);
  if (
    !shell.created ||
    !shell.running ||
    shell.folder !== folder ||
    !validId.test(shell.id) ||
    isPairedHerdr(shell.id) !== herdr
  )
    throw new Error("That computer did not open the requested terminal in the selected project.");
  return { scope, machine, folder, id: shell.id };
}

export async function closePairedShell({ scope, machine, id }: PairedShell) {
  requireMachine(scope, machine);
  if (!validId.test(id)) throw new Error(disconnected);
  await hostTerminalClose(machine.id, id);
}

// Each data message is separately signed and the relay allows at most 6 KiB
// of JSON per request. Keep Unicode code points intact, including on paste.
export function* inputChunks(text: string) {
  let bytes = 0;
  let chunk = "";
  const encoder = new TextEncoder();
  for (const ch of text) {
    const length = encoder.encode(JSON.stringify(ch)).length - 2;
    if (bytes + length > 5000) {
      yield chunk;
      chunk = "";
      bytes = 0;
    }
    bytes += length;
    chunk += ch;
  }
  if (chunk) yield chunk;
}

export function connectPairedShell(
  { scope, machine, id, folder }: PairedShell,
  write: (bytes: Uint8Array, reset: boolean) => void,
  interrupt: (error: unknown) => void,
) {
  let active = true;
  let stream: HostStreamHandle<HostTerminalInfo> | undefined;
  let expected: number | undefined;
  let resolveInitial: (() => void) | undefined;
  const wakeAttachment = () => {
    resolveInitial?.();
    resolveInitial = undefined;
  };
  let nextWrite = 0;
  const pending: TerminalStreamEvent[] = [];
  const check = () => {
    if (!active || !validId.test(id)) throw new Error(disconnected);
    requireMachine(scope, machine);
  };
  const checkAttached = () => {
    check();
    if (!stream || expected === undefined) throw new Error(disconnected);
  };
  const release = () => {
    active = false;
    snapshots.clear();
    wakeAttachment();
    const closing = stream;
    stream = undefined;
    pending.length = 0;
    closing?.close();
  };
  const fail = (reason: unknown) => {
    if (!active) return;
    release();
    interrupt(reason);
  };
  const snapshots = snapshotReader(() => fail(new Error(disconnected)));
  const receive = (event: TerminalStreamEvent) => {
    if (!active) return;
    try {
      check();
      if (event.id !== id) throw new Error(disconnected);
      if (!stream) {
        if (pending.length >= maxSnapshotParts + 32) throw new Error(disconnected);
        pending.push(event);
        return;
      }
      if (event.event === "closed") throw new Error("The shell ended on that computer.");
      if (event.event === "state") return;
      const reset = event.event === "snapshot";
      if (!reset && event.event !== "output") throw new Error(disconnected);
      if (!Number.isSafeInteger(event.terminal_seq) || event.terminal_seq < 0)
        throw new Error(disconnected);
      if (!reset && event.terminal_seq !== expected) throw new Error(disconnected);
      const bytes = snapshots.read(event);
      if (!bytes) return;
      expected = event.terminal_seq + (reset ? 0 : bytes.length);
      if (!Number.isSafeInteger(expected)) throw new Error(disconnected);
      write(bytes, reset);
      wakeAttachment();
    } catch (error) {
      fail(error);
    }
  };
  const attach = async () => {
    try {
      check();
      stream = await hostAttachTerminal(
        machine.id,
        id,
        {
          onData: receive,
          onClose: () => fail(new Error(disconnected)),
        },
        { snapshotChunks: true },
      );
      check();
      if (stream.initial.id !== id || !stream.initial.running || stream.initial.folder !== folder)
        throw new Error(disconnected);
      // The control acknowledgement can precede the first redraw by
      // seconds. Keep stdin and resize inactive until the complete image
      // and byte cursor belong to this exact session. A cancelled wait
      // fails checkAttached and can never transfer input to a replacement.
      snapshots.waitForPart();
      for (const event of pending.splice(0)) receive(event);
      if (active && expected === undefined)
        await new Promise<void>((resolve) => {
          resolveInitial = resolve;
        });
      checkAttached();
    } catch (reason) {
      release();
      throw reason;
    }
  };
  return {
    ready: attach(),
    release,
    async resize(cols: number, rows: number) {
      checkAttached();
      await hostTerminalResize(machine.id, id, cols, rows);
    },
    async input(data: string) {
      checkAttached();
      for (const chunk of inputChunks(data)) {
        // Keep sustained typing below the relay's request budget. The xterm
        // input queue coalesces subsequent keys while this request is pending.
        const delay = nextWrite - performance.now();
        if (delay > 0) await new Promise((resolve) => setTimeout(resolve, delay));
        checkAttached();
        nextWrite = performance.now() + 330;
        await hostTerminalInput(machine.id, id, chunk);
      }
    },
  };
}
