import { AudioSession, VideoTrack, registerGlobals } from "@livekit/react-native";
import type { CallControls, CallVideo } from "@misty/live/calls/callTypes";
import { useLiveKitCall } from "@misty/live/calls/useLiveKitCall";
import { LocalVideoTrack, createLocalVideoTrack, setLogLevel, type Track } from "livekit-client";
import { useEffect, useRef, useState, type ComponentProps } from "react";
import { Platform } from "react-native";
import { create } from "zustand";
import { callBegan, callEnded, screenAllowed } from "../../../../modules/calls";
import type { CallEngine, Speaker } from "./engine";

// LiveKit is written for browsers. This gives it the phone's microphone, camera and network, and lets
// iOS start and stop its audio with the call.
registerGlobals();
setLogLevel("warn");

/** The camera the person is sending from, and which way it looks. */
const useCamera = create<{ track?: LocalVideoTrack; back: boolean }>(() => ({ back: false }));

const Session: CallEngine["Session"] = ({ call, maxPeople, onControls }) => {
  const controls = useLiveKitCall(call, maxPeople);
  useEffect(() => onControls(controls));

  useEffect(() => {
    if (Platform.OS !== "android") return;
    void AudioSession.startAudioSession();
    return () => void AudioSession.stopAudioSession();
  }, []);

  const { name } = call.place;
  const live = call.state === "live";
  useEffect(() => {
    // Joining asked for the microphone, which Android has to know before it lets a call go on in the background.
    if (!live) return;
    callBegan(name);
    return callEnded;
  }, [live, name]);

  useDeafened(controls);

  const camera = controls.people.find((person) => person.self)?.camera;
  useEffect(() => {
    // Turning the camera on always starts with the front one.
    useCamera.setState({ track: camera instanceof LocalVideoTrack ? camera : undefined, back: false });
    return () => useCamera.setState({ track: undefined, back: false });
  }, [camera]);
  return null;
};

/** Nothing plays a call's sound here but the phone itself, so not hearing anyone means stopping their tracks. */
function useDeafened({ people, deafened }: CallControls) {
  // Someone who unmutes starts to sound again by themself, so this looks each time the call changes.
  useEffect(() => {
    for (const person of people) for (const track of person.audio) track.mediaStreamTrack.enabled = !deafened;
  });
}

type Shown = ComponentProps<typeof VideoTrack>["trackRef"];

const Picture: CallEngine["Picture"] = ({ video, mirror, whole, stays }) => {
  const track = video as CallVideo & Track;
  const back = useCamera((state) => state.back && state.track === track);
  return (
    <VideoTrack
      key={track.sid}
      // It reads the track and its ID from this, and nothing else.
      trackRef={{ publication: { track, trackSid: track.sid } } as unknown as Shown}
      objectFit={whole ? "contain" : "cover"}
      mirror={mirror && !back}
      iosPIP={stays ? { enabled: true, startAutomatically: true, stopAutomatically: true, preferredSize: whole ? { width: 9, height: 16 } : { width: 3, height: 4 } } : undefined}
      style={{ flex: 1 }}
    />
  );
};

const OwnCamera: CallEngine["OwnCamera"] = ({ onFail }) => {
  const [track, setTrack] = useState<LocalVideoTrack>();
  const failed = useRef(onFail);
  failed.current = onFail;
  useEffect(() => {
    let gone = false;
    let made: LocalVideoTrack | undefined;
    createLocalVideoTrack().then(
      (next) => {
        if (gone) return void next.stop();
        made = next;
        setTrack(next);
      },
      () => {
        if (!gone) failed.current();
      },
    );
    return () => {
      gone = true;
      made?.stop();
    };
  }, []);
  return track ? <Picture video={track} mirror /> : null;
};

export const liveEngine: CallEngine = {
  Session,
  Picture,
  OwnCamera,
  pickSpeaker: () => void AudioSession.showAudioRoutePicker(),
  speakers: async () => (await AudioSession.getAudioOutputs()) as Speaker[],
  screenAllowed,
  hearOn: (speaker) => void AudioSession.selectAudioOutput(speaker),
  flipCamera: () => {
    const { track, back } = useCamera.getState();
    void track?.mediaStreamTrack
      .applyConstraints({ ...track.constraints, facingMode: back ? "user" : "environment" })
      .then(() => useCamera.setState((now) => (now.track === track ? { back: !back } : {})))
      .catch((error: unknown) => console.warn("The camera couldn’t be switched", error));
  },
};
