import { useCallback, useEffect, useMemo, useRef, useState, type RefObject } from "react";
import { notify } from "@misty-ui/desktop";
import { machineSizes, machineState, type MachineState } from "@misty/work/build/machines";
import { diskPathOf, parseRemoteFolder } from "@misty/work/project/remoteFolder";
import { useHostsStore } from "@/features/account";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { followBuild } from "@/native/build";
import { errorText } from "@/shared/lib/format";
import {
  resolveBuildThreadHostState,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";

/** A chat's own computer: which computer runs it, and what that one calls the chat's folders. */
export interface MachineChat {
  conversation: string;
  /** The account ID of the computer that runs it. Null for this one. */
  host: string | null;
  hostName: string;
  folder: string;
  checkout: string;
  /** Why this chat can never have one, whatever the computer says. */
  refused: string;
}

export const tellFailure = (error: unknown) => notify({ tone: "error", message: errorText(error) });

const onServer = (path: string) => {
  const at = parseRemoteFolder(path);
  return at?.kind === "ssh" || Boolean(at && parseRemoteFolder(at.path));
};

type Devices = Parameters<typeof resolveBuildThreadHostState>[2];

export function machineChatOf(
  thread: BuildThread,
  currentDeviceId: string | null,
  devices: Devices,
): MachineChat {
  const at = resolveBuildThreadHostState(thread, currentDeviceId, devices);
  const { host, refused } = folderHost(thread.checkoutPath, currentDeviceId);
  return {
    conversation: thread.id,
    host: at.isRemote ? (at.hostDeviceId ?? null) : host,
    hostName: at.isRemote ? (at.hostDeviceName ?? "that computer") : "this computer",
    folder: diskPathOf(thread.folderPath),
    checkout: diskPathOf(thread.checkoutPath),
    refused,
  };
}

export function useMachineChat(thread: BuildThread): MachineChat {
  const devices = useHostsStore((state) => state.devices);
  const currentDeviceId = useCurrentDeviceId();
  return useMemo(
    () => machineChatOf(thread, currentDeviceId, devices),
    [currentDeviceId, devices, thread],
  );
}

/** The computer to ask about a folder, for what is kept per folder. */
export function folderHost(
  path: string,
  currentDeviceId: string | null,
): { host: string | null; refused: string } {
  const at = parseRemoteFolder(path);
  return {
    host: at?.kind === "device" && at.name !== currentDeviceId ? at.name : null,
    refused: onServer(path) ? "A folder on a server can’t use one" : "",
  };
}

/** Whether something is really on screen. A tool behind another one, or in a hidden tab, isn't. */
export function useOnScreen(target: RefObject<HTMLElement | null>): boolean {
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const element = target.current;
    if (!element) return;
    const watch = new IntersectionObserver((entries) => {
      setSeen(entries.some((entry) => entry.isIntersecting));
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, [target]);
  return seen;
}

interface About {
  host: string | null;
  conversation?: string;
  folder?: string;
}

/**
 * Reads something about a machine, again when the background program says it changed, and every `every`
 * milliseconds. Another computer sends no such word, so there only the clock helps. A null `key` reads nothing.
 */
export function useMachineRead<T>(
  key: string | null,
  read: () => Promise<T>,
  every: number,
  about: About,
) {
  const [answer, setAnswer] = useState<{ key: string; data?: T; error?: string }>();
  const latest = useRef({ key, read });
  latest.current = { key, read };
  const busy = useRef<string | null>(null);

  const refresh = useCallback(async () => {
    const { key: asked, read: ask } = latest.current;
    if (asked === null || busy.current === asked) return;
    busy.current = asked;
    try {
      const data = await ask();
      if (latest.current.key === asked) setAnswer({ key: asked, data });
    } catch (error) {
      if (latest.current.key === asked)
        setAnswer((before) => ({
          key: asked,
          data: before?.key === asked ? before.data : undefined,
          error: errorText(error),
        }));
    } finally {
      if (busy.current === asked) busy.current = null;
    }
  }, []);

  const { host, conversation, folder } = about;
  useEffect(() => {
    if (key === null) return;
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, every);
    return () => window.clearInterval(timer);
  }, [every, key, refresh]);

  useEffect(() => {
    if (key === null || host) return;
    let stop: (() => void) | undefined;
    let over = false;
    void followBuild("machines", (event) => {
      const chat = event.conversation;
      const place = event.folder;
      if ((chat && chat === conversation) || (place && place === folder) || (!chat && !place))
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
  }, [conversation, folder, host, key, refresh]);

  // While nothing is asked, such as behind another tool, the last answer stays.
  const current = answer && (key === null || answer.key === key) ? answer : undefined;
  const put = useCallback((data: T) => {
    const { key: now } = latest.current;
    if (now !== null) setAnswer({ key: now, data });
  }, []);
  return { data: current?.data, error: current?.error, refresh, put };
}

const moving = (state: MachineState | undefined) =>
  !state ||
  state.setting_up ||
  ["getting", "queued", "starting", "setting_up"].includes(state.stage);

/** What a chat's machine is doing now. Nothing is asked while `on` is false. */
export function useMachineState(chat: MachineChat, on: boolean) {
  const [quick, setQuick] = useState(true);
  const read = useMachineRead(
    on && !chat.refused ? `state ${chat.host} ${chat.conversation}` : null,
    () => machineState({ conversation: chat.conversation }, chat.host),
    quick ? 2_000 : chat.host ? 6_000 : 10_000,
    chat,
  );
  const { data } = read;
  useEffect(() => setQuick(moving(data)), [data]);
  return read;
}

export function useMachineSizes(host: string | null, on: boolean) {
  return useMachineRead(on ? `sizes ${host}` : null, () => machineSizes(host), 30_000, { host });
}

/** Runs one request at a time and says what went wrong. */
export function useMachineAction() {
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
