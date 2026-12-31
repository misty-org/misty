import { useEffect, useRef, type ReactNode } from "react";
import { useLocation } from "react-router-dom";
import { Mic, MicOff } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  CallLeave,
  FloatingPip,
  IconButton,
  ViewportLayer,
} from "@misty-ui/desktop";
import { useMemberPicture } from "@/features/spaces";
import { avatarOutline } from "@/shared/lib/avatarDecoration";
import { personTone } from "@/shared/lib/personTone";
import { personInitials } from "@/shared/lib/personInitials";
import { OwnCallFace } from "./OwnCallFace";
import { useCallSession } from "./callSessionStore";
import type { CallPerson, CallVideo } from "@misty/work/calls/callTypes";
import { CallFullscreenFrame } from "./CallFullscreenFrame";
import { featured } from "@misty/work/calls/callStageOrder";
import { CallStageView } from "./CallView";

export const playing = new Map<CallVideo, HTMLVideoElement>();

export function CallTrackVideo({ track }: { track: CallVideo; self?: boolean }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    track.attach(element);
    playing.set(track, element);
    return () => {
      track.detach(element);
      if (playing.get(track) === element) playing.delete(track);
    };
  }, [track]);
  return <video ref={ref} autoPlay playsInline muted aria-hidden="true" />;
}

export function CallFace({ person, name }: { person: CallPerson; name: string }) {
  const face = useCallSession((state) => state.faceOf(person.id));
  const picture = useMemberPicture(person.id, face?.avatar_version ?? 0);
  return (
    <Avatar size="xl" tone={personTone(person.id)} outline={avatarOutline(face?.avatar_decoration)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

const exitFullscreen = () => useCallSession.getState().setFullscreen(false);

export function CallFullscreen() {
  const fullscreen = useCallSession((state) => state.fullscreen);
  const where = useCallSession((state) => state.where);
  if (!fullscreen || !where) return null;
  return (
    <CallFullscreenFrame title={where.title} onExit={exitFullscreen}>
      <CallStageView />
    </CallFullscreenFrame>
  );
}

export function CallMiniPlayer() {
  const where = useCallSession((state) => state.where);
  const controls = useCallSession((state) => state.controls);
  const pinned = useCallSession((state) => state.pinned);
  const fullscreen = useCallSession((state) => state.fullscreen);
  const corner = useCallSession((state) => state.pipCorner);
  const location = useLocation();
  if (!where || !controls || fullscreen || where.isHome(location)) return null;
  const video = featured(controls.people, pinned);
  const other =
    controls.people.find((person) => !person.self && person.speaking) ??
    controls.people.find((person) => !person.self);
  const self = controls.people.find((person) => person.self);
  let face: ReactNode = null;
  if (other) face = <CallFace person={other} name={other.name} />;
  else if (self) face = <OwnCallFace id={self.id} />;
  const isSelfVideo = Boolean(self && video && video === self.camera);
  const picture = video ? (
    <CallTrackVideo track={video} self={isSelfVideo} />
  ) : face ? (
    <span>
      <span className="grid size-full place-items-center">{face}</span>
    </span>
  ) : (
    <span />
  );
  return (
    <div className="pointer-events-auto">
      <FloatingPip
        label="Call"
        picture={picture}
        caption={where.title}
        corner={corner}
        onCornerChange={useCallSession.getState().setPipCorner}
        onOpen={where.open}
        openLabel="Go back to the call"
        actions={
          <>
            <IconButton
              label={controls.micOn ? "Mute" : "Unmute"}
              aria-pressed={!controls.micOn}
              onClick={controls.toggleMic}
            >
              {controls.micOn ? <Mic /> : <MicOff />}
            </IconButton>
            <CallLeave onClick={controls.leave} />
          </>
        }
      />
    </div>
  );
}

/** The call on the whole screen, or in the corner of any page but its own. */
export function CallWindows() {
  return (
    <>
      <CallFullscreen />
      <ViewportLayer layer="chrome" passthrough>
        <CallMiniPlayer />
      </ViewportLayer>
    </>
  );
}
