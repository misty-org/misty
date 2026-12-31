import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import type { FixTarget } from "@misty/work/build/fixes";
import { useHostsStore } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { followBuild } from "@/native/build";
import { errorText } from "@/shared/lib/format";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import {
  useBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { machineChatOf } from "@/desktop/shell/DesktopLayout/build-page/machine/useMachine";

/** A chat, and the computer that knows about its pull request and its proof. */
export interface ReviewChat {
  target: FixTarget;
  /** Null for this computer. */
  host: string | null;
  /** Why nothing can be known about it. */
  refused: string;
}

export const tellFailure = (error: unknown) => notify({ tone: "error", message: errorText(error) });

type Devices = Parameters<typeof machineChatOf>[2];

export function reviewChatOf(
  thread: BuildThread,
  currentDeviceId: string | null,
  devices: Devices,
): ReviewChat {
  const at = machineChatOf(thread, currentDeviceId, devices);
  return {
    // Another computer takes the folder from the chat itself.
    target: {
      conversation: thread.id,
      ...(at.host || at.refused ? {} : { checkout: at.checkout }),
    },
    host: at.host,
    refused: at.refused ? "Misty can’t look after a folder on a server" : "",
  };
}

/** The scope Build's chats are kept under in this window. */
export function useBuildScope(): string {
  const { account, profile, windowId } = useNavigationOwner();
  return globalScopeKey(account, profile, windowId);
}

/** Undefined for an ID that isn't one of Build's chats. */
export function useReviewChat(threadId: string | undefined): ReviewChat | undefined {
  const thread = useBuildThread(useBuildScope(), threadId);
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  return useMemo(
    () => (thread ? reviewChatOf(thread, currentDeviceId, devices) : undefined),
    [currentDeviceId, devices, thread],
  );
}

/**
 * Reads something about a chat, again when the background program says it changed. Another computer sends no such word,
 * so there the clock helps. `first` is true for the first read, which may take longer to be up to date. A null `key`
 * reads nothing.
 */
export function useReviewRead<T>(
  area: "fixes" | "proof",
  key: string | null,
  read: (first: boolean) => Promise<T>,
  about: { host: string | null; conversation?: string },
) {
  const [answer, setAnswer] = useState<{ key: string; data?: T; error?: string }>();
  const latest = useRef({ key, read });
  latest.current = { key, read };
  // A change made here is newer than an answer that was already on its way.
  const turn = useRef(0);

  const refresh = useCallback(async (first = false) => {
    const { key: asked, read: ask } = latest.current;
    if (asked === null) return;
    const mine = ++turn.current;
    const current = () => mine === turn.current && latest.current.key === asked;
    try {
      const data = await ask(first);
      if (current()) setAnswer({ key: asked, data });
    } catch (error) {
      if (current())
        setAnswer((before) => ({
          key: asked,
          data: before?.key === asked ? before.data : undefined,
          error: errorText(error),
        }));
    }
  }, []);
  const put = useCallback((data: T) => {
    turn.current += 1;
    if (latest.current.key !== null) setAnswer({ key: latest.current.key, data });
  }, []);

  const { host, conversation } = about;
  useEffect(() => {
    if (key === null) return;
    void refresh(true);
    const timer = window.setInterval(
      () => {
        if (document.visibilityState === "visible") void refresh();
      },
      host ? 15_000 : 60_000,
    );
    return () => window.clearInterval(timer);
  }, [host, key, refresh]);

  useEffect(() => {
    if (key === null || host) return;
    let stop: (() => void) | undefined;
    let over = false;
    void followBuild(area, (event) => {
      if (!conversation || !event.conversation || event.conversation === conversation)
        void refresh();
    })
      .then((unlisten) => {
        if (over) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => {
      over = true;
      stop?.();
    };
  }, [area, conversation, host, key, refresh]);

  const known = answer?.key === key ? answer : undefined;
  return { data: known?.data, error: known?.error, refresh, put };
}

/** Runs one request at a time and says what went wrong. */
export function useReviewAction() {
  const [busy, setBusy] = useState(false);
  const running = useRef(false);
  const run = useCallback(async <T>(work: () => Promise<T>): Promise<T | undefined> => {
    if (running.current) return undefined;
    running.current = true;
    setBusy(true);
    try {
      return await work();
    } catch (error) {
      tellFailure(error);
      return undefined;
    } finally {
      running.current = false;
      setBusy(false);
    }
  }, []);
  return { busy, run };
}
