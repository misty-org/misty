import { useEffect } from "react";
import { View } from "react-native";
import Animated, { useAnimatedStyle, useReducedMotion, useSharedValue, withDelay, withRepeat, withSequence, withTiming } from "react-native-reanimated";
import type { DocWriting, Place } from "../../../../modules/office";

/** The blinking line where typing goes. It stays lit for a moment each time it moves. */
export function Caret({ x, y, height, angle = 0 }: { x: number; y: number; height: number; angle?: number }) {
  const still = useReducedMotion();
  const lit = useSharedValue(1);
  useEffect(() => {
    lit.set(1);
    if (!still) lit.set(withDelay(500, withRepeat(withSequence(withTiming(0, { duration: 150 }), withDelay(350, withTiming(1, { duration: 150 })), withDelay(400, withTiming(1, { duration: 0 }))), -1)));
  }, [height, lit, still, x, y]);
  const blink = useAnimatedStyle(() => ({ opacity: lit.get() }));
  return <Animated.View pointerEvents="none" style={[{ left: x - 1, top: y, width: 2, height, transform: [{ rotate: `${angle}deg` }] }, blink]} className="absolute rounded-full bg-tone-blue" />;
}

const knob = "absolute size-2.5 rounded-full bg-tone-blue";

/** The caret, or what is selected, on one page or in one table that scrolls over it. */
export function DocMarks({ writing, scale, shown }: { writing: DocWriting; scale: number; shown: (place: Place) => boolean }) {
  const { caret, selected, object } = writing;
  const first = selected[0];
  const last = selected[selected.length - 1];
  const bar = "absolute w-0.5 bg-tone-blue";
  return (
    <View pointerEvents="none" className="absolute inset-0">
      {selected.filter(shown).map((place, index) => (
        <View
          key={index}
          style={{ left: place.x * scale, top: place.y * scale, width: Math.max(3, place.width * scale), height: place.height * scale, opacity: 0.22 }}
          className="absolute bg-tone-blue"
        />
      ))}
      {first && shown(first) ? (
        <>
          <View style={{ left: first.x * scale - 1, top: first.y * scale, height: first.height * scale }} className={bar} />
          <View style={{ left: first.x * scale - 5.5, top: first.y * scale - 9 }} className={knob} />
        </>
      ) : null}
      {last && shown(last) ? (
        <>
          <View style={{ left: (last.x + last.width) * scale - 1, top: last.y * scale, height: last.height * scale }} className={bar} />
          <View style={{ left: (last.x + last.width) * scale - 5.5, top: (last.y + last.height) * scale - 2 }} className={knob} />
        </>
      ) : null}
      {object && shown(object) ? (
        <View
          style={{ left: object.x * scale - 1, top: object.y * scale - 1, width: object.width * scale + 2, height: object.height * scale + 2 }}
          className="absolute border-2 border-tone-blue"
        >
          <View style={{ right: -6, bottom: -6 }} className={knob} />
        </View>
      ) : caret && !first && shown(caret) ? (
        <Caret x={caret.x * scale} y={caret.y * scale} height={caret.height * scale} />
      ) : null}
    </View>
  );
}
