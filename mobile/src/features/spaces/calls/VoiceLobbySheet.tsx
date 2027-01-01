import { useCallAudio } from "@misty/live/calls/callAudio";
import { useCallStore } from "@misty/live/calls/callStore";
import { whoIsHere } from "@misty/live/calls/callWords";
import { joinVoiceChannel } from "@misty/live/calls/voiceChannels";
import { BottomSheet, Button, CallControl, CallLobby, CallTile, Notice } from "@misty-ui/mobile";
import { Mic, MicOff, Video, VideoOff } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Faces } from "@/features/spaces/chats/Face";
import { useInVoice, usePhoneCall } from "@/state/callStore";
import { me, useChats } from "@/state/chatStore";
import type { Chat } from "@/state/chatTypes";
import { phoneSettings } from "@/app/shell/thisPhone";
import { engine } from "./engine";

/** Who is in a voice channel, and the way into its call. */
export function VoiceLobbySheet({
  chat,
  onClose,
  onJoined,
}: {
  chat?: Chat;
  onClose: () => void;
  onJoined: () => void;
}) {
  const [shown, setShown] = useState(chat);
  if (chat && chat !== shown) setShown(chat);
  const people = useChats((state) => state.people);
  const inside = useInVoice(shown?.spaceId, shown?.id);
  const elsewhere = useCallStore((state) => state.active?.place.name);
  const problem = usePhoneCall((state) =>
    state.news?.tone === "error" ? state.news.message : undefined,
  );
  const { micOn, toggleMic } = useCallAudio();
  const [cameraOn, setCameraOn] = useState(false);
  const [cameraFailed, setCameraFailed] = useState(false);
  const [joining, setJoining] = useState(false);
  const open = Boolean(chat);
  useEffect(() => {
    if (open) return;
    // The camera is only on while its picture is on the screen.
    setCameraOn(false);
    setCameraFailed(false);
  }, [open]);

  const others = inside
    .filter((id) => id !== me)
    .map(
      (id) =>
        people.find((person) => person.id === id) ?? {
          id,
          name: "Someone",
          presence: "online" as const,
        },
    );
  const join = async () => {
    if (!shown) return;
    setJoining(true);
    await joinVoiceChannel({ spaceId: shown.spaceId, channelId: shown.id, name: shown.name }, me, {
      video: cameraOn,
      muted: !micOn,
    });
    setJoining(false);
    if (useCallStore.getState().active?.place.channelId === shown.id) onJoined();
  };
  return (
    <BottomSheet open={open} onClose={onClose} title={shown?.name} label={shown?.name}>
      <CallLobby
        preview={
          cameraOn ? (
            <CallTile
              name="You"
              muted={!micOn}
              picture={
                <engine.OwnCamera
                  onFail={() => {
                    setCameraOn(false);
                    setCameraFailed(true);
                  }}
                />
              }
            />
          ) : undefined
        }
        faces={
          others.length ? (
            <Faces
              people={others}
              size="lg"
              label={others.map((person) => person.name).join(", ")}
            />
          ) : undefined
        }
        line={whoIsHere(others.map((person) => person.name))}
        controls={
          <>
            <CallControl
              label={micOn ? "Mute" : "Unmute"}
              icon={micOn ? Mic : MicOff}
              off={!micOn}
              onPress={toggleMic}
            />
            <CallControl
              label={cameraOn ? "Turn camera off" : "Turn camera on"}
              icon={cameraOn ? Video : VideoOff}
              off={!cameraOn}
              onPress={() => {
                setCameraFailed(false);
                setCameraOn(!cameraOn);
              }}
            />
          </>
        }
        action={
          <Button
            size="lg"
            variant="primary"
            label={elsewhere ? "Leave and join" : "Join"}
            accessibilityHint={elsewhere && `Leaves ${elsewhere}`}
            busy={joining}
            onPress={() => void join()}
          />
        }
      />
      {cameraFailed ? (
        <Notice
          tone="error"
          className="mx-4 mt-3"
          message={`The camera couldn’t be turned on. Allow it in ${phoneSettings}.`}
        />
      ) : null}
      {problem ? <Notice tone="error" className="mx-4 mt-3" message={problem} /> : null}
    </BottomSheet>
  );
}
