import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { refreshWatchedCachedResources } from "@/api/cache/cached_resource";
import { isDraftChat, useChatFolders } from "@/features/agents/shared-folders/chat_folder";

type Read = () => Promise<unknown>;

/** Long enough to see that something was read again when the answer comes at once. */
const LEAST_BUSY_MS = 600;

const OverviewReads = createContext<Set<Read> | null>(null);

/** Around a chat and its Overview, so the one Refresh in the Overview's bar reaches each section. */
export function OverviewReadsProvider(props: { children: ReactNode }) {
  const [reads] = useState(() => new Set<Read>());
  return <OverviewReads value={reads}>{props.children}</OverviewReads>;
}

/** Reads this again whenever the person refreshes the Overview. */
export function useOverviewRead(read: Read) {
  const reads = useContext(OverviewReads);
  const latest = useRef(read);
  useLayoutEffect(() => {
    latest.current = read;
  });
  useEffect(() => {
    if (!reads) return;
    const run = () => latest.current();
    reads.add(run);
    return () => {
      reads.delete(run);
    };
  }, [reads]);
}

/** Reads everything the Overview shows again. This computer's load reads itself every few seconds. */
export function useRefreshOverview(conversationId: string) {
  const reads = useContext(OverviewReads);
  const [busy, setBusy] = useState(false);
  const refresh = useCallback(async () => {
    setBusy(true);
    await Promise.allSettled([
      ...[...(reads ?? [])].map((read) => read()),
      refreshWatchedCachedResources("agents/folder-grants:"),
      refreshWatchedCachedResources(`agents/chat-changes:${conversationId}:`),
      refreshWatchedCachedResources(`agents/chat-outputs:${conversationId}`),
      isDraftChat(conversationId) ? null : useChatFolders.getState().load(conversationId),
      new Promise((done) => setTimeout(done, LEAST_BUSY_MS)),
    ]);
    setBusy(false);
  }, [conversationId, reads]);
  return { busy, refresh };
}
