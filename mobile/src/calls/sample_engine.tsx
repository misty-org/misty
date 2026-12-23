import { callHome } from "@misty/work/calls/call_home";
import { callAPI } from "@misty/work/calls/call_api";
import { useCallStore, type ActiveCall } from "@misty/work/calls/call_store";
import type { CallControls, CallPerson, CallVideo } from "@misty/work/calls/call_types";
import { Avatar, Text } from "@misty/ui-native";
import { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { me } from "@/model/chat_store";
import { useInVoice, useNoiseReduction } from "@/model/call_store";
import type { CallEngine } from "./engine";

// A call with nobody in it: invented people who talk in turns. Delete this file when the real one lands.

type Shown = { person: string; screen?: boolean };
const shown = new Map<CallVideo, Shown>();
const videos = new Map<string, CallVideo>();
function video(person: string, screen?: boolean) {
  const key = `${person}:${screen ? "screen" : "camera"}`;
  const known = videos.get(key);
  if (known) return known;
  const made = { attach: () => undefined, detach: () => undefined } as unknown as CallVideo;
  videos.set(key, made);
  shown.set(made, { person, screen });
  return made;
}

function Session({ call, onControls }: { call: ActiveCall; maxPeople: number; onControls: (controls: CallControls) => void }) {
  const inside = useInVoice(call.place.spaceId, call.place.channelId);
  const others = inside.filter((id) => id !== me);
  const [turn, setTurn] = useState(0);
  const [micOn, setMicOn] = useState(!call.muted);
  const [cameraOn, setCameraOn] = useState(call.video);
  const [deafened, setDeafened] = useState(() => callHome().audio.getState().value.deafened);
  const [hand, setHand] = useState(false);
  const [reaction, setReaction] = useState<CallPerson["reaction"]>();
  const [watching, setWatching] = useState<string[]>([]);
  const [silenced, setSilenced] = useState<string[]>([]);
  const [volumes, setVolumes] = useState<Record<string, number>>({});
  const noiseReduction = useNoiseReduction((state) => state.value);
  const sent = useRef(0);
  const live = call.state === "live";

  useEffect(() => {
    const timer = setTimeout(() => useCallStore.getState().setLive(), 900);
    return () => clearTimeout(timer);
  }, []);
  useEffect(() => {
    if (!live) return;
    const timer = setInterval(() => setTurn((now) => now + 1), 2600);
    return () => clearInterval(timer);
  }, [live]);
  useEffect(() => {
    if (!reaction) return;
    const timer = setTimeout(() => setReaction(undefined), 2400);
    return () => clearTimeout(timer);
  }, [reaction]);

  const talks = live && others.length ? others[turn % others.length] : undefined;
  useEffect(() => useCallStore.getState().setSpeaking(talks ? [talks] : []), [talks]);

  const people: CallPerson[] = [
    { id: me, name: "You", self: true, speaking: false, micOn, camera: cameraOn ? video(me) : undefined, sharing: false, watching: true, weak: false, hand, deafened, reaction, volume: 1, audio: [] },
    ...others.map((id, index): CallPerson => ({
      id,
      name: id,
      self: false,
      speaking: id === talks,
      micOn: !silenced.includes(id) && (index !== 2 || id === talks),
      camera: index === 1 ? video(id) : undefined,
      sharing: index === 0,
      screen: index === 0 && watching.includes(id) ? video(id, true) : undefined,
      watching: watching.includes(id),
      weak: index === 3,
      hand: index === 2,
      handPlace: index === 2 && hand ? 1 : undefined,
      deafened: false,
      volume: volumes[id] ?? 1,
      audio: [],
    })),
  ];
  if (hand && others.length > 2) people[0]!.handPlace = 2;

  const remember = (next: { muted?: boolean; deafened?: boolean }) => callHome().audio.getState().set((now) => ({ ...now, ...next }));
  const controls: CallControls = {
    room: null,
    people,
    micOn,
    cameraOn,
    screenOn: false,
    reconnecting: false,
    deafened,
    handUp: hand,
    noiseReduction,
    silentMic: false,
    offerLowerHand: false,
    toggleMic: () => {
      setMicOn(!micOn);
      remember({ muted: micOn });
    },
    toggleDeafen: () => {
      setDeafened(!deafened);
      remember({ deafened: !deafened });
      if (!deafened) setMicOn(false);
    },
    toggleHand: () => setHand(!hand),
    lowerHandOf: () => undefined,
    moderate: (person, action) => {
      const { notify } = callHome();
      void callAPI
        .moderateCall(call.room, action, person)
        .then(() => action === "mute" && setSilenced((now) => [...now, person]))
        .catch(() => notify({ message: action === "mute" ? "They couldn’t be muted." : "They couldn’t be removed from the call.", tone: "error" }));
    },
    react: (emoji) => setReaction({ key: ++sent.current, emoji }),
    setNoiseReduction: (on) => useNoiseReduction.getState().set(on),
    setVolume: (person, volume) => setVolumes((now) => ({ ...now, [person]: volume })),
    activeDevice: () => "",
    pickDevice: () => undefined,
    toggleCamera: () => setCameraOn(!cameraOn),
    toggleScreen: () => undefined,
    watch: (person, on) => setWatching((now) => (on ? [...now, person] : now.filter((id) => id !== person))),
    leave: () => useCallStore.getState().leave(),
  };
  useEffect(() => onControls(controls));
  return null;
}

function Picture({ video: from }: { video: CallVideo; mirror?: boolean; whole?: boolean }) {
  const what = shown.get(from);
  if (what?.screen)
    return (
      <View className="flex-1 justify-center bg-charcoal-card p-4">
        <Text size="caption" tone="muted">{"export async function charge(order) {\n  const intent = await payments.create({\n    amount: order.total,\n    currency: order.currency,\n  });\n  return intent.id;\n}"}</Text>
      </View>
    );
  return (
    <View className="flex-1 items-center justify-center bg-charcoal-active">
      <Avatar id={what?.person ?? me} name={what && what.person !== me ? what.person : "You"} size="xl" />
    </View>
  );
}

const OwnCamera = () => <Picture video={video(me)} />;

export const sampleEngine: CallEngine = { Session, Picture, OwnCamera, pickSpeaker: () => undefined, speakers: async () => ["speaker", "earpiece"], hearOn: () => undefined, flipCamera: () => undefined };
