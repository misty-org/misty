import { useCallback, useEffect, useMemo, useRef } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { apiRequest } from "@/api/client/request";
import { subscribeAccountEvents } from "@/api/accountEvents";
import { accountResets } from "@/features/account";
import { openLocalUrlInBrowser } from "@/features/browser";
import { errorText } from "@/shared/lib/format";
import { sharedBuildChatTopic } from "@misty/work/spaces/sharedBuildChats";
import {
  createSharedBuildWorkApi,
  openSharedPreview,
  sharedBuildChatHereTopic,
  sharedHereEveryMs,
  type SharedBuildDoes,
  type SharedBuildTogether,
} from "@misty/work/spaces/sharedBuildWork";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";

const api = createSharedBuildWorkApi(apiRequest);

const useTogetherStore = create<{ bySession: Record<string, SharedBuildTogether> }>(() => ({
  bySession: {},
}));

let generation = 0;
accountResets.listen(() => {
  generation += 1;
  useTogetherStore.setState({ bySession: {} });
});

/** The computer a chat runs on, when that isn't this one. */
export const hostOfChat = (
  thread: Pick<BuildThread, "hostDeviceId">,
  deviceId: string | null | undefined,
): string | undefined =>
  thread.hostDeviceId && thread.hostDeviceId !== deviceId ? thread.hostDeviceId : undefined;

async function loadTogether(sessionId: string): Promise<void> {
  const asked = generation;
  const together = await api.together(sessionId).catch(() => undefined);
  // Without an answer the last one stays; an ended share is told by the chat itself.
  if (!together || asked !== generation) return;
  useTogetherStore.setState(({ bySession }) => ({
    bySession: { ...bySession, [sessionId]: together },
  }));
}

/** Who is here, what they did and what waits. `present` tells the others that this person looks at the chat. */
export function useSharedBuildTogether(
  account: string,
  sessionId: string,
  { enabled, present }: { enabled: boolean; present: boolean },
) {
  const together = useTogetherStore((state) => state.bySession[sessionId]);
  const typing = useRef({ until: 0, told: false });

  useEffect(() => {
    if (!enabled || !sessionId || !account || account === "local") return;
    void loadTogether(sessionId);
    // Someone who closed Misty without a word is only missed by looking again.
    const again = window.setInterval(() => void loadTogether(sessionId), 2 * sharedHereEveryMs);
    const stop = subscribeAccountEvents(account, (event) => {
      if (
        event.topic === "reset" ||
        ((event.topic === sharedBuildChatTopic || event.topic === sharedBuildChatHereTopic) &&
          (!event.id || event.id === sessionId))
      ) {
        void loadTogether(sessionId);
      }
    });
    return () => {
      window.clearInterval(again);
      stop();
    };
  }, [account, enabled, sessionId]);

  useEffect(() => {
    if (!enabled || !present || !sessionId || !account || account === "local") return;
    const say = () => {
      if (document.visibilityState !== "visible") return;
      const types = typing.current.until > Date.now();
      typing.current.told = types;
      void api.here(sessionId, true, types).catch(() => undefined);
    };
    say();
    const again = window.setInterval(say, sharedHereEveryMs);
    document.addEventListener("visibilitychange", say);
    return () => {
      window.clearInterval(again);
      document.removeEventListener("visibilitychange", say);
      void api.here(sessionId, false, false).catch(() => undefined);
    };
  }, [account, enabled, present, sessionId]);

  /** Called with the draft each time it changes. */
  const typed = useCallback(
    (draft: string) => {
      const types = Boolean(draft.trim());
      const now = Date.now();
      const again = types && typing.current.told && now > typing.current.until - 2_000;
      typing.current.until = types ? now + 6_000 : 0;
      if (types === typing.current.told && !again) return;
      typing.current.told = types;
      void api.here(sessionId, true, types).catch(() => undefined);
    },
    [sessionId],
  );

  /** Whether it reached the server. What the owner's computer makes of it shows in the list. */
  const act = useCallback(
    async (does: SharedBuildDoes): Promise<boolean> => {
      try {
        await api.act(sessionId, crypto.randomUUID(), does);
        return true;
      } catch (error) {
        notify({ tone: "error", message: errorText(error) });
        return false;
      } finally {
        void loadTogether(sessionId);
      }
    },
    [sessionId],
  );

  return useMemo(() => ({ together, typed, act }), [act, together, typed]);
}

/** Opens the app of someone else's chat in the person's own Browser. */
export async function showSharedPreview(sessionId: string, previewId: string): Promise<void> {
  try {
    openLocalUrlInBrowser((await openSharedPreview(sessionId, previewId)).url);
  } catch (error) {
    notify({ tone: "error", message: errorText(error) });
  }
}
