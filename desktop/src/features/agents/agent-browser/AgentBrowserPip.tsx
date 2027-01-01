import { useEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  ExternalLink,
  Gauge,
  Hand,
  Maximize2,
  Minimize2,
  PictureInPicture2,
  Play,
  X,
  Zap,
} from "lucide-react";
import { IconButton, notify } from "@misty-ui/desktop";
import { aiSurfaceAPI } from "@features/agents/runs/invocations/api";
import { chatKey } from "@features/agents/conversations/state/draftChat";
import { useOnScreen } from "@shared/lib/useOnScreen";
import { hasTauriInternals } from "@shared/platform/tauri";
import { useAgentBrowser } from "./agentBrowserStore";
import { useAgentBrowserPip, type FloatingPage } from "./agentBrowserPipStore";
import { hostAddress } from "./hostAddress";
import { PagePicture } from "./PagePicture";
import { openAgentPage } from "./showAgentPage";
import { usePictured, type PicturedTab } from "./usePictured";
import { useRunAgent } from "./useRunAgent";

type CursorPacing = "normal" | "fast" | "instant";
const PACING_ORDER: CursorPacing[] = ["normal", "fast", "instant"];
const PACING_LABEL: Record<CursorPacing, string> = {
  normal: "Normal speed (280ms glide) — click for Fast",
  fast: "Fast speed (80ms glide) — click for Instant",
  instant: "Instant speed (no animation) — click for Normal",
};
const isPacing = (value: string): value is CursorPacing =>
  (PACING_ORDER as string[]).includes(value);

const MARGIN = 12;
/** The bar over the picture, for keeping all of it on screen. */
const BAR = 48;

const titleOf = (page: PicturedTab) =>
  page.url ? hostAddress(page.url) : page.title || "Agent browser";

function PacingButton() {
  const [pacing, setPacing] = useState<CursorPacing>("normal");
  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    void invoke<string>("browser_agent_pacing_get")
      .then((value) => {
        if (active && isPacing(value)) setPacing(value);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);
  const cycle = async () => {
    const next = PACING_ORDER[(PACING_ORDER.indexOf(pacing) + 1) % PACING_ORDER.length];
    try {
      const applied = await invoke<string>("browser_agent_pacing_set", { pacing: next });
      if (isPacing(applied)) setPacing(applied);
      notify({ message: `Agent browser speed: ${applied}` });
    } catch {
      notify({ message: "Could not change agent browser speed." });
    }
  };
  return (
    <IconButton label={PACING_LABEL[pacing]} onClick={() => void cycle()}>
      {pacing === "instant" ? <Zap /> : <Gauge />}
    </IconButton>
  );
}

/** The live view in a corner of its chat, or of the window for a page that floats away from its chat. */
function Floating({ page, over }: { page: PicturedTab; over: "chat" | "window" }) {
  const pos = useAgentBrowserPip((state) => state.pos);
  const agentId = useRunAgent(page.runId);
  const [pausedRun, setPausedRun] = useState<string>();
  const drag = useRef<{ x: number; y: number; right: number; bottom: number } | null>(null);
  const { conversationId, scope, runId } = page;
  const paused = page.working && runId !== undefined && pausedRun === runId;
  const width = pos.wide ? 440 : 320;
  const height = Math.round((width * 9) / 16) + BAR;

  const togglePause = async () => {
    if (!runId) return;
    const ok = paused
      ? await aiSurfaceAPI.resumeInvocation(runId).catch(() => false)
      : await aiSurfaceAPI.pauseInvocation(runId).catch(() => false);
    if (ok) setPausedRun(paused ? undefined : runId);
    else notify({ tone: "error", message: "Couldn't change agent browser state." });
  };

  const grab = (event: PointerEvent<HTMLDivElement>) => {
    if ((event.target as HTMLElement).closest("button")) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, y: event.clientY, right: pos.x, bottom: pos.y };
  };
  const move = (event: PointerEvent<HTMLDivElement>) => {
    const from = drag.current;
    if (!from) return;
    const box = event.currentTarget.closest<HTMLElement>("[role=region]")?.offsetParent;
    const room = {
      width: box?.clientWidth ?? window.innerWidth,
      height: box?.clientHeight ?? window.innerHeight,
    };
    const within = (value: number, most: number) => Math.max(MARGIN, Math.min(most, value));
    useAgentBrowserPip
      .getState()
      .setPosition(
        within(from.right + from.x - event.clientX, room.width - width - MARGIN),
        within(from.bottom + from.y - event.clientY, room.height - height - MARGIN),
        false,
      );
  };
  const drop = () => {
    if (!drag.current) return;
    drag.current = null;
    useAgentBrowserPip.getState().persistPosition();
  };

  const pip = useAgentBrowserPip.getState();
  return (
    <PagePicture
      page={page}
      title={titleOf(page)}
      agentId={agentId}
      paused={paused}
      onGrab={{ onPointerDown: grab, onPointerMove: move, onPointerUp: drop }}
      className={over === "chat" ? "absolute z-40" : "fixed z-40"}
      style={{
        right: `clamp(${MARGIN}px, ${pos.x}px, calc(100% - ${width + MARGIN}px))`,
        bottom: `clamp(${MARGIN}px, ${pos.y}px, calc(100% - ${height + MARGIN}px))`,
        width: `${width}px`,
        maxWidth: `calc(100% - ${2 * MARGIN}px)`,
      }}
      actions={
        <>
          <PacingButton />
          {page.working && runId ? (
            <IconButton
              label={paused ? "Resume agent" : "Pause agent"}
              onClick={() => void togglePause()}
            >
              {paused ? <Play /> : <Hand />}
            </IconButton>
          ) : null}
          <IconButton
            label={pos.wide ? "Smaller view" : "Larger view"}
            onClick={() => pip.toggleWide()}
          >
            {pos.wide ? <Minimize2 /> : <Maximize2 />}
          </IconButton>
          <IconButton
            label="Pop out of Misty"
            onClick={() => pip.popOut({ conversationId, scope })}
          >
            <PictureInPicture2 />
          </IconButton>
          <IconButton
            label="Open in Browser pane"
            onClick={() => {
              pip.unpin(conversationId);
              openAgentPage({ conversationId, scope });
            }}
          >
            <ExternalLink />
          </IconButton>
          <IconButton label="Close floating view" onClick={() => pip.close(conversationId, runId)}>
            <X />
          </IconButton>
        </>
      }
    />
  );
}

/** The live view of the page this chat's agent works on, over the chat while it is on screen. */
export function ChatPicture({
  conversationId,
  frame,
}: {
  conversationId: string;
  /** The chat it floats over. */
  frame: RefObject<HTMLElement | null>;
}) {
  const chat = chatKey(conversationId);
  const hasPages = useAgentBrowser((state) => Boolean(state.chats[chat]?.views.length));
  return hasPages ? <OverChat key={chat} chat={chat} frame={frame} /> : null;
}

function OverChat({ chat, frame }: { chat: string; frame: RefObject<HTMLElement | null> }) {
  const onScreen = useOnScreen(frame);
  const pinned = useAgentBrowserPip((state) =>
    state.pinned?.conversationId === chat ? state.pinned.scope : undefined,
  );
  const popped = useAgentBrowserPip((state) => state.popped?.conversationId === chat);
  const page = usePictured(chat, pinned);
  useEffect(
    () => (onScreen ? useAgentBrowserPip.getState().chatShown(chat) : undefined),
    [chat, onScreen],
  );
  return onScreen && !popped && page ? <Floating page={page} over="chat" /> : null;
}

function OverWindow({ conversationId, scope }: FloatingPage) {
  const page = usePictured(conversationId, scope);
  return page ? <Floating page={page} over="window" /> : null;
}

/** Keeps the small window over other apps on the page the agent works on. */
function PoppedOut({ conversationId, scope }: FloatingPage) {
  const page = usePictured(conversationId, scope, true);
  const agentId = useRunAgent(page?.runId);
  const shown = page
    ? JSON.stringify({
        viewId: page.viewId,
        tabId: page.scope,
        conversationId,
        runId: page.runId ?? null,
        agentId: agentId ?? null,
        title: titleOf(page),
        working: page.working,
      })
    : undefined;
  useEffect(() => {
    if (!shown) return useAgentBrowserPip.getState().popIn();
    void invoke("browser_live_picture_pop_out", { page: JSON.parse(shown) }).catch(() => {
      useAgentBrowserPip.getState().popIn();
      notify({ tone: "error", message: "Couldn't pop out the page. Try again." });
    });
  }, [shown]);
  return null;
}

interface PoppedIn {
  page: { tabId: string; conversationId: string; runId: string | null; working: boolean };
  how: "back" | "open" | "close";
}

function notePoppedIn({ page, how }: PoppedIn) {
  const { conversationId, tabId: scope } = page;
  const pip = useAgentBrowserPip.getState();
  pip.popIn();
  if (how === "close") pip.close(conversationId, page.runId ?? undefined);
  else if (how === "open") openAgentPage({ conversationId, scope });
  // The open chat shows its agent's page by itself.
  else if (!page.working || !pip.shown[conversationId]) pip.pin({ conversationId, scope });
}

/** What floats over the whole window, and the window's side of the picture that was popped out of it. */
export function AgentBrowserPip() {
  const pinned = useAgentBrowserPip((state) =>
    state.pinned && !state.shown[state.pinned.conversationId] ? state.pinned : null,
  );
  const popped = useAgentBrowserPip((state) => state.popped);
  const isOut = popped !== null;
  useEffect(() => {
    // Also as the window loads: a small window from before belongs to nobody any more.
    if (!isOut && hasTauriInternals())
      void invoke("browser_live_picture_pop_in", { how: "close" }).catch(() => undefined);
  }, [isOut]);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const listener = getCurrentWebview().listen<PoppedIn>(
      "misty://page-picture-closed",
      ({ payload }) => notePoppedIn(payload),
    );
    return () => void listener.then((stop) => stop());
  }, []);
  return (
    <>
      {pinned && popped?.conversationId !== pinned.conversationId ? (
        <OverWindow key={`${pinned.conversationId}:${pinned.scope}`} {...pinned} />
      ) : null}
      {popped ? <PoppedOut key={popped.conversationId} {...popped} /> : null}
    </>
  );
}
