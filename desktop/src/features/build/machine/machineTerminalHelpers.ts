import {
  closeMachineTerminal,
  openMachineTerminal,
  readMachineTerminal,
  resizeMachineTerminal,
  writeMachineTerminal,
} from "@misty/agent-kit/build/machines";
import { inputChunks } from "@misty/core/terminal/deviceShell";
import { create } from "zustand";
import { TERMINAL_GONE } from "@features/agents";
import type { MachineChat } from "./useMachine";

type Place = Pick<MachineChat, "conversation" | "host">;

/** The shells open in each chat's computer. They go on while the tool is closed, and are here when it opens again. */
export const useMachineTerminals = create<{
  byChat: Record<string, { ids: string[]; active: string }>;
}>(() => ({ byChat: {} }));

const put = (conversation: string, ids: string[], active: string) =>
  useMachineTerminals.setState(({ byChat }) => ({
    byChat: { ...byChat, [conversation]: { ids, active } },
  }));

export async function newMachineTerminal({ conversation, host }: Place): Promise<void> {
  const { terminal_id: id } = await openMachineTerminal({ conversation, cols: 80, rows: 24 }, host);
  const before = useMachineTerminals.getState().byChat[conversation]?.ids ?? [];
  put(conversation, [...before, id], id);
}

export const showMachineTerminal = (conversation: string, id: string) =>
  put(conversation, useMachineTerminals.getState().byChat[conversation]?.ids ?? [id], id);

export function dropMachineTerminal(conversation: string, id: string): void {
  const open = useMachineTerminals.getState().byChat[conversation];
  if (!open) return;
  const ids = open.ids.filter((other) => other !== id);
  put(conversation, ids, open.active === id ? (ids[ids.length - 1] ?? "") : open.active);
}

export async function endMachineTerminal({ conversation, host }: Place, id: string): Promise<void> {
  dropMachineTerminal(conversation, id);
  await closeMachineTerminal({ conversation, terminal_id: id }, host);
}

const pause = (time: number) => new Promise<void>((resolve) => setTimeout(resolve, time));
const bytesOf = (data: string) => Uint8Array.from(atob(data), (ch) => ch.charCodeAt(0));

/** Shows a shell of the chat's computer in a terminal view and types into it, until it is released. */
export function connectMachineTerminal(
  { conversation, host }: Place,
  terminal_id: string,
  write: (bytes: Uint8Array, reset: boolean) => void,
  interrupt: (error: unknown) => void,
) {
  let active = true;
  let offset = 0;
  let nextWrite = 0;
  const release = () => {
    active = false;
  };
  const fail = (reason: unknown) => {
    if (!active) return;
    release();
    interrupt(reason);
  };
  const read = async () => {
    const answer = await readMachineTerminal({ conversation, terminal_id, offset }, host);
    if (!active) return false;
    if (answer.data) write(bytesOf(answer.data), offset === 0);
    offset = answer.next;
    if (answer.ended) fail(new Error(TERMINAL_GONE));
    return Boolean(answer.data);
  };
  const follow = async () => {
    try {
      while (active) {
        const more = await read();
        // Another computer takes only so many requests in a minute.
        if (host) await pause(more ? 250 : 500);
        else if (!more) await pause(30);
      }
    } catch (error) {
      fail(error);
    }
  };
  const ready = read().then(() => void follow());
  return {
    ready,
    release,
    async resize(cols: number, rows: number) {
      if (active) await resizeMachineTerminal({ conversation, terminal_id, cols, rows }, host);
    },
    async input(data: string) {
      for (const chunk of inputChunks(data)) {
        const delay = nextWrite - performance.now();
        if (delay > 0) await pause(delay);
        if (!active) return;
        nextWrite = performance.now() + (host ? 330 : 0);
        await writeMachineTerminal({ conversation, terminal_id, data: chunk }, host);
      }
    },
  };
}
