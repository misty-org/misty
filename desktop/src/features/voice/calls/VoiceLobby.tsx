import { useCallback, useEffect, useRef, useState } from "react";
import { Mic, MicOff, Video, VideoOff } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  CallControl,
  CallLobby,
  CallTile,
  LobbyFaces,
  notify,
  useTouch,
} from "@misty/ui";
import { useMemberPicture, useSpacesStore, useVoicePresence } from "@/features/spaces";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { MicrophoneMenu, useCallAudio } from "./CallAudioControls";
import { DeviceChoices } from "./DeviceChoices";
import { OwnCallFace, useOwnCallName } from "./OwnCallFace";
import { useSavedCamera } from "./call_devices";

const nobody: string[] = [];

function whoIsHere(names: string[]): string {
  const [first, second, third] = names;
  if (names.length === 0) return "No one’s here yet";
  if (names.length === 1) return `${first} is here`;
  if (names.length === 2) return `${first} and ${second} are here`;
  if (names.length === 3) return `${first}, ${second} and ${third} are here`;
  return `${first}, ${second} and ${names.length - 2} others are here`;
}

function LobbyAvatar({
  userId,
  name,
  version,
  slot,
  size,
}: {
  userId: string;
  name: string;
  version: number;
  slot?: number | null;
  size: "lg" | "xl";
}) {
  const picture = useMemberPicture(userId, version, slot);
  return (
    <Avatar size={size} tone={personTone(userId)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

function CameraPreview({
  deviceId,
  onReady,
  onUnavailable,
}: {
  deviceId: string;
  onReady: (id: string) => void;
  onUnavailable: () => void;
}) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const video = ref.current;
    let active = true;
    let stream: MediaStream | null = null;
    if (typeof navigator === "undefined" || !navigator.mediaDevices?.getUserMedia) {
      onUnavailable();
      return;
    }
    const failed = () => {
      if (active) onUnavailable();
    };
    void navigator.mediaDevices
      .getUserMedia({ video: deviceId ? { deviceId: { exact: deviceId } } : true, audio: false })
      .then((next) => {
        if (!active) {
          next.getTracks().forEach((track) => track.stop());
          return;
        }
        stream = next;
        const track = next.getVideoTracks()[0];
        if (!video || !track || track.readyState === "ended") return failed();
        track.addEventListener("ended", failed);
        video.srcObject = next;
        onReady(deviceId);
      })
      .catch(failed);
    return () => {
      active = false;
      if (video) video.srcObject = null;
      stream?.getTracks().forEach((track) => {
        track.removeEventListener("ended", failed);
        track.stop();
      });
    };
  }, [deviceId, onReady, onUnavailable]);
  return <video ref={ref} autoPlay playsInline muted aria-hidden="true" />;
}

export function VoiceLobby({
  spaceId,
  channelId,
  title,
  joining = false,
  onJoin,
}: {
  spaceId: string;
  channelId: string;
  title?: string;
  joining?: boolean;
  onJoin: (start: { video: boolean; muted: boolean }) => void;
}) {
  const touch = useTouch();
  const userId = useSignedInUserId();
  const ownName = useOwnCallName();
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const presentIds = useVoicePresence((state) => state.bySpace[spaceId]?.[channelId] ?? nobody);
  const audio = useCallAudio();
  const [cameraOn, setCameraOn] = useState(false);
  const [previewDevice, setPreviewDevice] = useState<string | null>(null);
  const cameraFailed = useCallback(() => {
    setCameraOn(false);
    setPreviewDevice(null);
    notify({
      message: "Camera preview unavailable. Check camera access or choose another camera.",
      tone: "error",
    });
  }, []);
  const cameraDevice = useSavedCamera((state) => state.value);
  const size = cameraOn ? "lg" : "xl";

  const others = presentIds
    .filter((id) => id !== userId)
    .map((id) => {
      const member = members?.find((m) => m.user_id === id);
      return {
        id,
        name: member?.name ?? "Someone",
        version: member?.avatar_version ?? 0,
        slot: member?.portrait_slot,
      };
    });

  return (
    <CallLobby
      title={title}
      line={whoIsHere(others.map((person) => person.name))}
      faces={
        others.length > 0 ? (
          <LobbyFaces
            size={size}
            people={others.map((person) => ({
              id: person.id,
              name: person.name,
              face: (
                <LobbyAvatar
                  userId={person.id}
                  name={person.name}
                  version={person.version}
                  slot={person.slot}
                  size={size}
                />
              ),
            }))}
          />
        ) : !touch && !cameraOn && userId ? (
          <OwnCallFace id={userId} />
        ) : undefined
      }
      preview={
        cameraOn ? (
          <CallTile
            name={ownName || "You"}
            muted={!audio.micOn}
            mirror
            picture={
              <CameraPreview
                deviceId={cameraDevice}
                onReady={setPreviewDevice}
                onUnavailable={cameraFailed}
              />
            }
          />
        ) : undefined
      }
      controls={
        <>
          <CallControl
            label={audio.micOn ? "Mute" : "Unmute"}
            off={!audio.micOn}
            onClick={audio.toggleMic}
            menuLabel="Microphone settings"
            menu={<MicrophoneMenu audio={audio} />}
          >
            {audio.micOn ? <Mic /> : <MicOff />}
          </CallControl>
          <CallControl
            label={cameraOn ? "Turn camera off" : "Turn camera on"}
            off={!cameraOn}
            onClick={() => {
              setPreviewDevice(null);
              setCameraOn((on) => !on);
            }}
            menuLabel="Cameras"
            menu={
              <DeviceChoices
                kind="videoinput"
                value={cameraDevice}
                onPick={(deviceId) => useSavedCamera.getState().set(deviceId)}
              />
            }
          >
            {cameraOn ? <Video /> : <VideoOff />}
          </CallControl>
        </>
      }
      action={
        <Button
          variant="primary"
          disabled={!userId || joining || (cameraOn && previewDevice !== cameraDevice)}
          onClick={() => onJoin({ video: cameraOn, muted: !audio.micOn })}
        >
          Join
        </Button>
      }
    />
  );
}
