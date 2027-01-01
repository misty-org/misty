import { useCallStore } from "@misty/live/calls/callStore";
import { featured } from "@misty/live/calls/callStageOrder";
import { callLine } from "@misty/live/calls/callWords";
import type { CallControls } from "@misty/live/calls/callTypes";
import { CallControl, CallLeave, CallStrip, Notice } from "@misty-ui/mobile";
import { Mic, MicOff } from "lucide-react-native";
import { memo, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import Animated, { FadeIn, FadeOut } from "react-native-reanimated";
import { SafeAreaInsetsContext, useSafeAreaInsets } from "react-native-safe-area-context";
import { usePhoneCall } from "@/state/callStore";
import { keepPicture, onSmall } from "../../../../modules/calls";
import { engine } from "./engine";

// It tells this page about the call each time it draws, which mustn’t make it draw again.
const Session = memo(engine.Session);

function CallPictureHost({ active }: { active: boolean }) {
  const pinned = usePhoneCall((state) => state.pinned);
  const people = usePhoneCall((state) => state.controls?.people);
  const video = people && featured(people, pinned);
  // Android makes the whole app small, so then only the picture is drawn.
  const [small, setSmall] = useState(false);
  useEffect(() => {
    const listener = onSmall(setSmall);
    return () => listener?.remove();
  }, []);
  const kept = active && Boolean(video);
  useEffect(() => keepPicture(kept), [kept]);
  if (!small) return null;
  return (
    <View className="absolute inset-0 bg-charcoal-bg">
      {video ? <engine.Picture whole video={video} /> : null}
    </View>
  );
}

/**
 * Holds the call over every page, so it goes on wherever the person is. Away from the call's own page
 * its strip takes the top of the screen, and the pages start under it.
 */
export function CallHost({
  onCallPage,
  onOpen,
  children,
}: {
  onCallPage: boolean;
  onOpen: () => void;
  children: ReactNode;
}) {
  const active = useCallStore((state) => state.active);
  const maxPeople = useCallStore((state) => state.config?.max_people ?? 15);
  const micOn = usePhoneCall((state) => state.controls?.micOn);
  const reconnecting = usePhoneCall((state) => Boolean(state.controls?.reconnecting));
  const news = usePhoneCall((state) => state.news);
  const insets = useSafeAreaInsets();
  const around = useContext(SafeAreaInsetsContext);
  const room = active?.room;

  useEffect(() => useCallStore.getState().loadConfig(), []);
  // Leaving a call takes what it showed with it.
  useEffect(
    () => () => usePhoneCall.setState({ controls: null, pinned: null, sharerId: null }),
    [room],
  );
  const show = useCallback((next: CallControls) => usePhoneCall.setState({ controls: next }), []);

  const strip = Boolean(active) && !onCallPage;
  const inside = useMemo(() => (around && strip ? { ...around, top: 0 } : around), [around, strip]);
  const live = active?.state === "live";
  return (
    <View className="flex-1 bg-charcoal-bg">
      {active ? (
        <Session key={active.room} call={active} maxPeople={maxPeople} onControls={show} />
      ) : null}
      {active && strip ? (
        <CallStrip
          title={active.place.name}
          line={callLine(live, reconnecting)}
          waiting={!live || reconnecting}
          onPress={onOpen}
        >
          <CallControl
            small
            label={micOn ? "Mute" : "Unmute"}
            icon={micOn ? Mic : MicOff}
            off={micOn === false}
            disabled={!live}
            onPress={() => usePhoneCall.getState().controls?.toggleMic()}
          />
          <CallLeave small onPress={() => useCallStore.getState().leave()} />
        </CallStrip>
      ) : null}
      <View className="flex-1">
        <SafeAreaInsetsContext.Provider value={inside}>{children}</SafeAreaInsetsContext.Provider>
      </View>
      <CallPictureHost active={live} />
      {news ? (
        <Animated.View
          key={news.key}
          entering={FadeIn.duration(160)}
          exiting={FadeOut.duration(160)}
          pointerEvents="none"
          className="absolute inset-x-3"
          style={{ top: insets.top + 54 }}
        >
          <View className="rounded-xl border-[0.5px] border-charcoal-border-strong bg-charcoal-card">
            <Notice message={news.message} tone={news.tone} />
          </View>
        </Animated.View>
      ) : null}
    </View>
  );
}
