import { useCallStage } from "@misty/live/calls/callStageOrder";
import { callReactions } from "@misty/live/calls/callReactions";
import { useCallStore } from "@misty/live/calls/callStore";
import { callLine, callNotices, whoIsHere } from "@misty/live/calls/callWords";
import type { CallControls, CallPerson } from "@misty/live/calls/callTypes";
import {
  Button,
  CallBar,
  CallControl,
  CallLeave,
  CallReactions,
  CallStage,
  CallTile,
  EmptyState,
  Icon,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Ellipsis,
  Hand,
  HeadphoneOff,
  Headphones,
  Mic,
  MicOff,
  Smile,
  Video,
  VideoOff,
  Volume2,
} from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Face } from "@/features/spaces/chats/Face";
import { usePhoneCall } from "@/state/callStore";
import { me, useChats } from "@/state/chatStore";
import type { Pages } from "@/app/shell/pages";
import { CallPersonSheet } from "./CallPersonSheet";
import { CallSoundSheet } from "./CallSoundSheet";
import { engine } from "./engine";

/** The call this phone is in: everyone in it, and its controls. */
export function CallScreen({ navigation }: NativeStackScreenProps<Pages, "Call">) {
  const active = useCallStore((state) => state.active);
  const controls = usePhoneCall((state) => state.controls);
  const was = useRef(Boolean(active));
  // The page goes when the call does, whoever ended it.
  useEffect(() => {
    if (was.current && !active && navigation.canGoBack()) navigation.goBack();
    was.current = Boolean(active);
  }, [active, navigation]);
  const others = controls?.people.filter((person) => !person.self).length ?? 0;
  const [adjusting, setAdjusting] = useState(false);
  const live = active?.state === "live";
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={active?.place.name ?? "Call"}
        line={
          !active
            ? undefined
            : live && !controls?.reconnecting
              ? `${others + 1} in the call`
              : callLine(live, Boolean(controls?.reconnecting))
        }
        leading={<Icon icon={Volume2} color="cream-muted" />}
        onBack={navigation.goBack}
        actions={
          active ? (
            <IconButton
              label="Sound, camera and screen"
              icon={Ellipsis}
              onPress={() => setAdjusting(true)}
            />
          ) : null
        }
      />
      {!active ? (
        <EmptyState title="Join a call from a voice channel in Social" />
      ) : controls && live ? (
        <Stage controls={controls} spaceId={active.place.spaceId} />
      ) : (
        <PaneLoading label="Joining the call" />
      )}
      <CallSoundSheet open={adjusting} onClose={() => setAdjusting(false)} controls={controls} />
    </View>
  );
}

function Stage({ controls, spaceId }: { controls: CallControls; spaceId: string }) {
  const { bottom } = useSafeAreaInsets();
  const pinned = usePhoneCall((state) => state.pinned);
  const sharerId = usePhoneCall((state) => state.sharerId);
  const known = useChats((state) => state.people);
  const [heldId, setHeldId] = useState<string>();
  const [reacting, setReacting] = useState(false);
  const { people, sharers, sharer, focus, corner, rest } = useCallStage(
    controls.people,
    pinned,
    sharerId,
  );
  // One picture goes with the person when they leave Misty: whoever is in front, or else the first with a camera.
  const kept =
    focus?.kind === "screen"
      ? undefined
      : focus?.kind === "person" && !focus.person.self && focus.person.camera
        ? focus.person
        : people.find((person) => !person.self && person.camera);
  const nameOf = (person: CallPerson) =>
    person.self ? "You" : (known.find((item) => item.id === person.id)?.name ?? "Someone");
  const alone = people.length === 1;

  const face = (person: CallPerson, size: "lg" | "xl") => {
    const who = known.find((item) => item.id === person.id);
    return (
      <Face
        person={who ?? { id: person.id, name: nameOf(person), presence: "online" }}
        size={size}
      />
    );
  };
  const tile = (person: CallPerson, size: "lg" | "xl") => (
    <CallTile
      key={person.id}
      name={nameOf(person)}
      picture={
        person.camera ? (
          <engine.Picture video={person.camera} mirror={person.self} stays={person === kept} />
        ) : undefined
      }
      face={face(person, size)}
      speaking={person.speaking}
      muted={!person.micOn}
      deafened={person.deafened}
      weak={person.weak}
      hand={person.hand}
      handPlace={person.handPlace}
      reaction={person.reaction}
      hint={alone ? undefined : "Opens what you can do about them"}
      onPress={alone ? undefined : () => setHeldId(person.id)}
    />
  );
  const small = Boolean(focus) || people.length > 4;

  let front;
  if (focus?.kind === "person") front = tile(focus.person, "xl");
  else if (focus?.kind === "screen" && focus.person.screen)
    front = (
      <CallTile
        zooms
        name={`${nameOf(focus.person)}’s screen`}
        picture={<engine.Picture whole stays video={focus.person.screen} />}
      />
    );
  else if (focus)
    front = (
      <View className="flex-1 items-center justify-center gap-3 rounded-xl bg-control-hover px-6">
        {face(focus.person, "xl")}
        <Text tone="muted" className="text-center">
          {nameOf(focus.person)} is sharing their screen
        </Text>
        <Button
          size="lg"
          variant="primary"
          label="Watch"
          onPress={() => controls.watch(focus.person.id, true)}
        />
      </View>
    );

  return (
    <View className="flex-1" style={{ paddingBottom: bottom }}>
      <View className="min-h-0 flex-1 gap-2 px-3 pt-3">
        {controls.reconnecting ? <Notice message={callNotices.reconnecting} /> : null}
        {controls.offerLowerHand ? (
          <Notice
            message={callNotices.handUp.message}
            action={{ label: callNotices.handUp.action, onPress: controls.toggleHand }}
          />
        ) : null}
        {controls.screenOn ? (
          <Notice
            message="You’re sharing your screen"
            action={{ label: "Stop", onPress: () => controls.toggleScreen() }}
          />
        ) : null}
        {alone ? (
          <Text size="meta" tone="muted" className="py-1 text-center">
            {whoIsHere([])}
          </Text>
        ) : null}
        <CallStage
          focus={front}
          pip={corner ? tile(corner, "lg") : undefined}
          dimmed={controls.reconnecting}
        >
          {rest.map((person) => tile(person, small ? "lg" : "xl"))}
        </CallStage>
        {focus && (sharers.length > 1 || focus.kind !== "offer") ? (
          <View className="flex-row flex-wrap gap-2">
            {focus.kind === "person" ? (
              <Button
                label="Show everyone"
                onPress={() => usePhoneCall.setState({ pinned: null })}
              />
            ) : null}
            {focus.kind === "screen" ? (
              <Button
                label="Stop watching"
                onPress={() => controls.watch(focus.person.id, false)}
              />
            ) : null}
            {focus.kind !== "person" && sharers.length > 1
              ? sharers.map((person) => (
                  <Button
                    key={person.id}
                    label={nameOf(person)}
                    accessibilityLabel={`${nameOf(person)}’s screen`}
                    variant={person.id === sharer?.id ? "primary" : "secondary"}
                    onPress={() => usePhoneCall.setState({ sharerId: person.id })}
                  />
                ))
              : null}
          </View>
        ) : null}
      </View>
      {reacting ? <CallReactions reactions={callReactions} onPick={controls.react} /> : null}
      <CallBar>
        <CallControl
          label={controls.micOn ? "Mute" : "Unmute"}
          icon={controls.micOn ? Mic : MicOff}
          off={!controls.micOn}
          onPress={controls.toggleMic}
        />
        <CallControl
          label={controls.deafened ? "Undeafen" : "Deafen"}
          icon={controls.deafened ? HeadphoneOff : Headphones}
          off={controls.deafened}
          onPress={controls.toggleDeafen}
        />
        <CallControl
          label={controls.cameraOn ? "Turn camera off" : "Turn camera on"}
          icon={controls.cameraOn ? Video : VideoOff}
          off={!controls.cameraOn}
          onPress={controls.toggleCamera}
        />
        <CallControl
          label={controls.handUp ? "Lower hand" : "Raise hand"}
          icon={Hand}
          on={controls.handUp}
          onPress={controls.toggleHand}
        />
        <CallControl
          label={reacting ? "Hide reactions" : "Reactions"}
          icon={Smile}
          on={reacting}
          onPress={() => setReacting(!reacting)}
        />
        <CallLeave onPress={controls.leave} />
      </CallBar>
      <CallPersonSheet
        person={people.find((person) => person.id === heldId)}
        name={(person) => nameOf(person)}
        spaceId={spaceId}
        controls={controls}
        pinned={pinned}
        me={me}
        onClose={() => setHeldId(undefined)}
      />
    </View>
  );
}
