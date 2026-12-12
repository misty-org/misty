import { useEffect, useRef, useState } from "react";
import { Mic, MicOff, Video, VideoOff, Volume2 } from "lucide-react";
import {
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  CallControl,
  CallLobby,
  CallTile,
  ChannelHeader,
  ErrorState,
  FramedPage,
  lazyTool,
  ToolSuspense,
  LobbyFaces,
  PaneLoading,
} from "@misty/ui";
import { useWorkspaceViewTitle } from "@/features/app-windows";
import {
  useMemberPicture,
  useSpaceConversations,
  useSpacesStore,
  useVoicePresence,
  watchVoicePresence,
} from "@/features/spaces";
import { useSignedInUserId } from "@/shared/lib/signed_in_account";
import { personInitials } from "@/shared/lib/person_initials";
import { personTone } from "@/shared/lib/person_tone";
import { useCallStore } from "./call_store";
import { useCallSession } from "./call_session_store";
import { joinVoiceChannel } from "./voice_channels";
import { MicrophoneMenu, useCallAudio } from "./CallAudioControls";
import { DeviceChoices } from "./DeviceChoices";
import { OwnCallFace, useOwnCallName } from "./OwnCallFace";
import { useSavedCamera } from "./call_devices";

const nobody: string[] = [];

const LazyCallStageView = lazyTool(() =>
  import("./CallView").then((module) => ({ default: module.CallStageView })),
);

function LobbyAvatar({ userId, name, version }: { userId: string; name: string; version: number }) {
  const picture = useMemberPicture(userId, version);
  return (
    <Avatar size="lg" tone={personTone(userId)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

function CameraPreview({ deviceId }: { deviceId: string }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const video = ref.current;
    let active = true;
    let stream: MediaStream | null = null;
    if (typeof navigator === "undefined" || !navigator.mediaDevices?.getUserMedia) return;
    void navigator.mediaDevices
      .getUserMedia({ video: deviceId ? { deviceId: { ideal: deviceId } } : true, audio: false })
      .then((next) => {
        if (!active) {
          next.getTracks().forEach((track) => track.stop());
          return;
        }
        stream = next;
        if (video) video.srcObject = next;
      })
      .catch(() => undefined);
    return () => {
      active = false;
      if (video) video.srcObject = null;
      stream?.getTracks().forEach((track) => track.stop());
    };
  }, [deviceId]);
  return <video ref={ref} autoPlay playsInline muted aria-hidden="true" />;
}

export function VoiceChannelPage({
  spaceId,
  channelId,
  workspaceTabId,
}: {
  spaceId: string;
  channelId: string;
  workspaceTabId?: string;
}) {
  const { conversations } = useSpaceConversations(spaceId);
  const name = conversations.find((item) => item.id === channelId)?.title ?? "Voice channel";
  const userId = useSignedInUserId();
  const ownName = useOwnCallName();
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const presentIds = useVoicePresence((state) => state.bySpace[spaceId]?.[channelId] ?? nobody);
  const here = useCallStore(
    (state) =>
      state.active?.place.kind === "voice" &&
      state.active.place.spaceId === spaceId &&
      state.active.place.channelId === channelId,
  );
  const ready = useCallSession((state) => Boolean(state.controls));
  const fullscreen = useCallSession((state) => state.fullscreen);
  const audio = useCallAudio();
  const [cameraOn, setCameraOn] = useState(false);
  const cameraDevice = useSavedCamera((state) => state.value);
  const [joining, setJoining] = useState(false);
  const [failed, setFailed] = useState(false);
  const joiningRef = useRef(false);

  useEffect(() => watchVoicePresence(spaceId), [spaceId]);
  useWorkspaceViewTitle(workspaceTabId, name);
  useEffect(() => {
    setFailed(false);
    setJoining(false);
    joiningRef.current = false;
  }, [spaceId, channelId]);

  const join = () => {
    if (!userId || joiningRef.current) return;
    joiningRef.current = true;
    setJoining(true);
    setFailed(false);
    void joinVoiceChannel({ spaceId, channelId, name }, userId, {
      video: cameraOn,
      muted: !audio.micOn,
    }).finally(() => {
      joiningRef.current = false;
      setJoining(false);
      if (!useCallStore.getState().active) setFailed(true);
    });
  };

  const others = presentIds.filter((id) => id !== userId);
  const otherPeople = others.map((id) => {
    const member = members?.find((m) => m.user_id === id);
    return {
      id,
      name: member?.name ?? "Someone",
      version: member?.avatar_version ?? 0,
    };
  });

  return (
    <FramedPage header={<ChannelHeader icon={Volume2} name={name} />}>
      {here && ready ? (
        fullscreen ? null : (
          <ToolSuspense label="Opening the call" what="the call">
            <LazyCallStageView />
          </ToolSuspense>
        )
      ) : joining || here ? (
        <PaneLoading label="Joining the call" />
      ) : failed ? (
        <ErrorState
          title="Couldn’t join"
          line={name}
          action={{ label: "Try again", variant: "secondary", onClick: join }}
        />
      ) : (
        <CallLobby
          title={name}
          faces={
            otherPeople.length > 0 ? (
              <LobbyFaces
                people={otherPeople.map((person) => ({
                  id: person.id,
                  name: person.name,
                  face: (
                    <LobbyAvatar userId={person.id} name={person.name} version={person.version} />
                  ),
                }))}
              />
            ) : undefined
          }
          preview={
            <CallTile
              name={ownName || "You"}
              muted={!audio.micOn}
              mirror
              picture={cameraOn ? <CameraPreview deviceId={cameraDevice} /> : undefined}
              face={userId ? <OwnCallFace id={userId} /> : undefined}
            />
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
                onClick={() => setCameraOn((on) => !on)}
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
            <Button variant="primary" disabled={!userId} onClick={join}>
              Join
            </Button>
          }
        />
      )}
    </FramedPage>
  );
}
