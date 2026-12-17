import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { useUserStore } from "@/features/account/core";
import { useShortcutHandler } from "@/features/shortcuts";
import { hubAPI, spaceCoreEvent, type SpaceEvent, type SpaceHub } from "@/features/spaces";
import { CoreVoiceSession, reportsToSpeak } from "@/features/voice/core/core_voice_session";
import {
  installCoreVoiceRealtime,
  setCoreVoiceJoined,
  syncCoreVoiceTurn,
  useCoreVoiceStore,
} from "@/features/voice/core/core_voice_store";
import type { ActiveCall } from "./call_store";
import { useCallSession } from "./call_session_store";
import type { CallControls } from "./use_live_kit_call";

const speechModel = "scribe_v2_realtime";

export function useCallOrchestrator(
  call: ActiveCall,
  controls: CallControls,
  live: boolean,
  nameOf: (userId: string) => string,
) {
  const { spaceId, channelId } = call.place;
  const me = useUserStore((state) => state.me?.id || state.accountId || "");
  const [loadedHub, setHub] = useState<SpaceHub | null>(null);
  const hub = loadedHub?.space_id === spaceId ? loadedHub : null;
  const status = useCoreVoiceStore((state) => state.byChannel[channelId]);
  const session = useRef<CoreVoiceSession | null>(null);
  const room = useRef(controls.room);
  room.current = controls.room;
  const people = useRef(controls.people);
  people.current = controls.people;

  useEffect(() => {
    let current = true;
    void hubAPI
      .get(spaceId)
      .then((result) => {
        if (current) setHub(result);
      })
      .catch(() => {
        if (current) setHub(null);
      });
    return () => {
      current = false;
    };
  }, [spaceId, live]);

  useEffect(() => {
    if (!live) return;
    installCoreVoiceRealtime();
    syncCoreVoiceTurn(spaceId, channelId);
  }, [spaceId, channelId, live]);

  useEffect(
    () => () => {
      session.current?.dispose();
      session.current = null;
    },
    [spaceId, channelId, me],
  );

  const joined = Boolean(status?.joined);
  const holder = status?.holderUserId ?? null;
  const state = status?.state ?? "deafened";

  useEffect(() => {
    if (!joined) session.current?.interruptSpeech();
  }, [joined]);

  const ensureSession = useCallback(() => {
    session.current ??= new CoreVoiceSession({
      spaceId,
      channelId,
      userId: me,
      speechModel,
      room: room.current,
      getPresentUserIds: () => new Set(people.current.map((person) => person.id)),
    });
    session.current.updateOptions({ room: room.current });
    return session.current;
  }, [spaceId, channelId, me]);

  const talk = useCallback(() => {
    if (!joined) return false;
    void ensureSession().toggleHotkey();
  }, [joined, ensureSession]);

  const pendingReports = useCoreVoiceStore((state) => state.pendingReports.length);

  useEffect(() => {
    if (!joined || !me) return;
    const since = Date.now();
    const heard = new Set<string>();
    let current = true;
    const onCoreEvent = (event: Event) => {
      const detail = (event as CustomEvent<SpaceEvent>).detail;
      if (detail?.space_id !== spaceId || detail.type !== "core.message.created") return;
      void hubAPI
        .listMessages(spaceId)
        .then(({ messages }) => {
          if (!current) return;
          for (const item of reportsToSpeak(messages, spaceId, me, since, heard)) {
            heard.add(item.report.taskId);
            useCoreVoiceStore.getState().enqueueReport(item);
          }
        })
        .catch(() => undefined);
    };
    window.addEventListener(spaceCoreEvent, onCoreEvent);
    return () => {
      current = false;
      window.removeEventListener(spaceCoreEvent, onCoreEvent);
      useCoreVoiceStore.getState().clearReports();
    };
  }, [joined, spaceId, channelId, me]);

  useEffect(() => {
    if (!joined || state !== "deafened" || !pendingReports) return;
    void ensureSession()
      .maybeSpeakNextReport()
      .catch((error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "Couldn't say the report",
          tone: "error",
        }),
      );
  }, [joined, state, pendingReports, ensureSession]);

  useShortcutHandler("call.talk_to_core", talk, live);

  const name = hub?.name ?? "";
  const who = holder === me ? "you" : holder ? nameOf(holder) : "";
  const line =
    state === "listening"
      ? `${name}, listening to ${who}`
      : state === "thinking"
        ? `${name}, thinking`
        : state === "speaking"
          ? `${name}, speaking`
          : name;
  const available = Boolean(hub?.enabled && hub.conversation_id);
  const hasKey = Boolean(hub?.voice_key_saved);

  useEffect(() => {
    useCallSession.setState({
      orchestrator: available
        ? {
            name,
            joined,
            speaking: state === "speaking",
            status: line,
            talking: holder === me && state === "listening",
            join: () => {
              if (hasKey) setCoreVoiceJoined(spaceId, channelId, true);
              else notify({ message: `Add an ElevenLabs key in ${name} first.`, tone: "error" });
            },
            leave: () => setCoreVoiceJoined(spaceId, channelId, false),
            talk: () => void talk(),
          }
        : null,
    });
  }, [available, hasKey, name, joined, state, line, holder, me, spaceId, channelId, talk]);
}
