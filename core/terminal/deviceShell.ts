import {
  hostAttachTerminal,
  hostTerminalClose,
  hostTerminalInput,
  hostTerminalResize,
  hostTransport,
} from "@misty/agent-kit/host/hostRequests";
import type { HostStreamHandle, HostTerminalInfo, TerminalStreamEvent } from "@misty/agent-kit/host/hostTypes";

/** A shell that runs on one of the owner's computers. This device only shows it and types into it. */
export type DeviceShell = { computerId: string; id: string; folder: string };
type Inventory = { scope: string; folders: string[]; terminals: HostTerminalInfo[] };

/** Throws when this device may no longer use the computer. It is asked before and after every request. */
export type ShellCheck = () => void;

const validId = /^paired-[a-f0-9]{32}-[a-f0-9]{32}$/;
export const shellEnded = "The shell ended on that computer.";
export const disconnected =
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

// Only the signed, scoped inventory can authorize an open. Older hosts return
// an unscoped terminal list, which must not be displayed or used as fallback.
export async function shellInventory(computerId: string, check: ShellCheck) {
  check();
  const result = await hostTransport().request<Inventory>(computerId, "terminal.list", {
    scope: "personal",
  });
  check();
  if (
    result.scope !== "personal" ||
    !Array.isArray(result.folders) ||
    !Array.isArray(result.terminals)
  )
    throw new Error("Update Misty on that computer to use paired project shells.");
  const folders = result.folders.filter((path) => typeof path === "string" && path.length > 0);
  const shells = result.terminals.flatMap((entry): DeviceShell[] =>
    entry.running && entry.folder && validId.test(entry.id) && folders.includes(entry.folder)
      ? [{ computerId, id: entry.id, folder: entry.folder }]
      : [],
  );
  return { folders, shells };
}

export async function openShell(
  computerId: string,
  folder: string,
  check: ShellCheck,
): Promise<DeviceShell> {
  check();
  if (!folder) throw new Error("Choose one of your workspaces on that computer.");
  // Match compact_args on hosts using serde_json's sorted map. The device
  // proof authenticates the exact JSON bytes, including the order of keys.
  type Answer = HostTerminalInfo | { stillWorking: string };
  const { request } = hostTransport();
  let shell = await request<Answer>(computerId, "terminal.open", { folder, scope: "personal" });
  check();
  // A server can take longer to answer than one request may.
  while ("stillWorking" in shell) {
    shell = await request<Answer>(computerId, "app.wait", { id: shell.stillWorking });
    check();
  }
  if (!shell.created || !shell.running || shell.folder !== folder || !validId.test(shell.id))
    throw new Error("That computer did not open the requested terminal in the selected project.");
  return { computerId, folder, id: shell.id };
}

export async function closeShell({ computerId, id }: DeviceShell, check: ShellCheck) {
  check();
  if (!validId.test(id)) throw new Error(disconnected);
  await hostTerminalClose(computerId, id);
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

/** Shows a shell here and types into it, until it is released or something goes wrong. */
export function connectShell(
  { computerId, id, folder }: DeviceShell,
  allowed: ShellCheck,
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
    allowed();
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
      if (event.event === "closed") throw new Error(shellEnded);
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
        computerId,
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
      await hostTerminalResize(computerId, id, cols, rows);
    },
    async input(data: string) {
      checkAttached();
      for (const chunk of inputChunks(data)) {
        // Keep sustained typing below the relay's request budget. The xterm
        // input queue coalesces subsequent keys while this request is pending.
        const delay = nextWrite - performance.now();
        if (delay > 0) await new Promise<void>((resolve) => setTimeout(resolve, delay));
        checkAttached();
        nextWrite = performance.now() + 330;
        await hostTerminalInput(computerId, id, chunk);
      }
    },
  };
}
