import { useCallback, useEffect, useMemo, useRef } from "react";
import { useNavigate } from "react-router-dom";
import type { Track } from "livekit-client";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useTouch, useNotice } from "@misty/ui";
import { useUserStore } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import type { ActiveCall } from "./call_store";
import { callPath, useCallSession } from "./call_session_store";
import { useLiveKitCall } from "./use_live_kit_call";
import { useCallShortcuts } from "./use_call_shortcuts";
import { useCallOrchestrator } from "./use_call_orchestrator";

function TrackAudio({ track, muted }: { track: Track; muted: boolean }) {
  const ref = useRef<HTMLAudioElement>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    track.attach(element);
    return () => {
      track.detach(element);
    };
  }, [track]);
  return <audio ref={ref} autoPlay hidden muted={muted} />;
}

export function CallSession({ call, maxPeople }: { call: ActiveCall; maxPeople: number }) {
  const controls = useLiveKitCall(call, maxPeople);
  const spaceMembers = useSpacesStore((state) => state.membersBySpace[call.place.spaceId]);
  const nameOf = useCallback(
    (userId: string) =>
      spaceMembers?.find((member) => member.user_id === userId)?.name ?? "Someone",
    [spaceMembers],
  );
  const me = useUserStore((state) => state.me);
  const faceOf = useCallback(
    (userId: string) =>
      spaceMembers?.find((member) => member.user_id === userId) ??
      (me && me.id === userId ? me : undefined),
    [spaceMembers, me],
  );
  const live = call.state === "live";
  useCallShortcuts(controls, live);
  useCallOrchestrator(call, controls, live, nameOf);
  const touch = useTouch();
  const navigate = useNavigate();
  const title = call.place.name;
  const homePath = callPath(call);
  const where = useMemo(
    () => ({
      kind: "people" as const,
      title,
      live,
      canShow: true,
      voiceSpaceId: call.place.spaceId,
      voiceChannelId: call.place.channelId,
      open: () => (touch ? requestOpenRoute(homePath) : navigate(homePath)),
      isHome: ({ pathname }: { pathname: string }) =>
        pathname === homePath || pathname.startsWith(`${homePath}/`),
    }),
    [title, live, call.place.spaceId, call.place.channelId, navigate, homePath, touch],
  );

  useEffect(() => {
    useCallSession.getState().publish({
      where,
      controls: {
        ...controls,
        people: controls.people.map((person) => ({ ...person, name: nameOf(person.id) })),
      },
      nameOf,
      faceOf,
    });
  }, [where, controls, nameOf, faceOf]);
  useEffect(() => () => useCallSession.getState().clear(), []);
  useNotice(controls.reconnecting, {
    message: "Reconnecting. Your audio and video come back on their own.",
  });
  useNotice(Boolean(controls.audioBlocked) && !controls.deafened, {
    message: "Call audio was paused by the browser.",
    action: { label: "Enable audio", onSelect: () => controls.startAudio?.() },
  });
  useNotice(controls.offerLowerHand, {
    message: "You’re talking with your hand up.",
    action: { label: "Lower hand", onSelect: controls.toggleHand },
  });
  useNotice(controls.silentMic && controls.micOn && !controls.reconnecting, {
    message: "Your microphone isn’t picking anything up.",
    action: {
      label: "Choose another",
      onSelect: () => useCallSession.getState().setDevicesOpen("audio"),
    },
  });

  return (
    <>
      {controls.people.flatMap((person) =>
        person.audio.map((track) => (
          <TrackAudio
            key={track.sid ?? track.mediaStreamTrack.id}
            track={track}
            muted={controls.deafened}
          />
        )),
      )}
    </>
  );
}
