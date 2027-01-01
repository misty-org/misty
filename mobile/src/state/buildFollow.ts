import type { BuildArea } from "@misty/agent-kit/build/buildRequests";
import { hostSubscribe } from "@misty/agent-kit/host/hostRequests";
import { useCallback, useEffect, useState } from "react";
import { onLiveOpen } from "./live";
import { useLoaded } from "./loaded";
import type { Computer } from "./types";

/** Something changed in a part of Build. Without an area, some of it may have been missed. */
type Listener = (area?: string, change?: unknown) => void;
type Followed = { listeners: Set<Listener>; close?: () => void; opening: boolean; again?: ReturnType<typeof setTimeout> };

/** The computers a page here listens to. All pages about one computer share what it says. */
const followed = new Map<string, Followed>();
const AGAIN_MS = 4000;

async function open(computerId: string, on: Followed) {
  if (on.opening || on.close) return;
  on.opening = true;
  clearTimeout(on.again);
  on.again = undefined;
  let over = false;
  const lost = () => {
    over = true;
    on.close = undefined;
    if (!on.listeners.size) return;
    clearTimeout(on.again);
    on.again = setTimeout(() => void open(computerId, on), AGAIN_MS);
  };
  try {
    const stream = await hostSubscribe(computerId, {
      onData: (event) => {
        if (event.event === "build.changed") for (const tell of on.listeners) tell(event.area, event.change);
      },
      onClose: lost,
    });
    if (!on.listeners.size) stream.close();
    else if (!over) {
      on.close = stream.close;
      for (const tell of on.listeners) tell();
    }
  } catch {
    lost();
  } finally {
    on.opening = false;
  }
}

// A stream ends with the connection. It is opened again as soon as there is one.
onLiveOpen(() => {
  for (const [id, on] of followed) void open(id, on);
});

/** Hears what changes in Build on a computer until the answer is called. */
export function followBuild(computerId: string, listener: Listener): () => void {
  const on = followed.get(computerId) ?? { listeners: new Set<Listener>(), opening: false };
  followed.set(computerId, on);
  on.listeners.add(listener);
  void open(computerId, on);
  return () => {
    on.listeners.delete(listener);
    if (on.listeners.size) return;
    clearTimeout(on.again);
    on.close?.();
    on.close = undefined;
    // One that is still opening closes itself, unless someone listens again by then.
    if (followed.get(computerId) === on && !on.opening) followed.delete(computerId);
  };
}

/** What a change is about, when it says so. */
const about = (change: unknown) => (change && typeof change === "object" ? (change as { conversation?: unknown }).conversation : undefined);

/**
 * Asks a computer about a part of Build, and again whenever that changes there. `conversation` is the chat it is about.
 * Nothing is asked while the computer is away.
 */
export function useBuild<Answer>(
  computer: Computer | undefined,
  area: BuildArea,
  /** What is asked, so that another question is another answer. */
  what: string,
  ask: (computerId: string) => Promise<Answer>,
  conversation?: string,
) {
  const id = computer?.online ? computer.id : undefined;
  const { answer: read, problem, loading, reload } = useLoaded(id ? `${id} ${area} ${what} ${conversation ?? ""}` : "", () => (id ? ask(id) : Promise.reject(new Error("Its computer is off."))));
  // What doing something answered is newer than what was read before it.
  const [taken, setTaken] = useState<{ over: Answer | undefined; answer: Answer }>();
  useEffect(() => {
    if (!id) return;
    let soon: ReturnType<typeof setTimeout> | undefined;
    const stop = followBuild(id, (changed, change) => {
      if (changed && changed !== area) return;
      const chat = about(change);
      if (conversation && chat !== undefined && chat !== conversation) return;
      // An agent that works changes things many times a second.
      soon ??= setTimeout(() => {
        soon = undefined;
        reload();
      }, 300);
    });
    return () => {
      clearTimeout(soon);
      stop();
    };
  }, [area, conversation, id, reload]);
  const take = useCallback((answer: Answer) => setTaken({ over: read, answer }), [read]);
  return { answer: taken && taken.over === read ? taken.answer : read, problem, loading, reload, take };
}

/** Computers count some times in seconds and some in milliseconds. */
export const millis = (at: number) => (at < 1e12 ? at * 1000 : at);
