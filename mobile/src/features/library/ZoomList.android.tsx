import { useImperativeHandle, useRef, useState } from "react";
import { View, type FlatList } from "react-native";
import { Gesture, GestureDetector } from "react-native-gesture-handler";
import Animated, { cancelAnimation, scrollTo, useAnimatedReaction, useAnimatedRef, useAnimatedScrollHandler, useAnimatedStyle, useSharedValue, withDecay } from "react-native-reanimated";
import { scheduleOnRN } from "react-native-worklets";
import type { ZoomListProps } from "./ZoomList";

/**
 * A list that two fingers zoom. Android's scroll views don't zoom, so the whole list is drawn larger
 * from its top left corner. It still scrolls down by itself, and a finger takes it sideways.
 */
export function ZoomList<Item>({ ref, most, onMove, onSettle, ListFooterComponent, ...props }: ZoomListProps<Item>) {
  const list = useAnimatedRef<FlatList<Item>>();
  const zoom = useSharedValue(1);
  /** How far it is to the side in points of the screen, and how far down in the list's own. */
  const x = useSharedValue(0);
  const y = useSharedValue(0);
  const size = useSharedValue({ width: 0, height: 0 });
  /** What is under the two fingers, in the list's own points. */
  const held = useSharedValue({ x: 0, y: 0, zoom: 1 });
  const [near, setNear] = useState(false);
  const native = useRef<FlatList<Item>>(null);

  useImperativeHandle(ref, () => ({
    scrollToOffset: ({ offset, animated }) => native.current?.scrollToOffset({ offset: offset / zoom.get(), animated }),
    scrollToIndex: (to) => native.current?.scrollToIndex(to),
  }), [zoom]);

  const moved = (atX: number, atY: number, by: number) => onMove?.({ x: atX, y: atY, zoom: by });
  useAnimatedReaction(
    () => ({ x: x.get(), y: y.get() * zoom.get(), zoom: zoom.get() }),
    (now, before) => {
      if (before && (now.x !== before.x || now.y !== before.y || now.zoom !== before.zoom)) scheduleOnRN(moved, now.x, now.y, now.zoom);
    },
  );
  const settled = (to: number) => {
    setNear(to > 1);
    onSettle?.(to);
  };
  const scroll = useAnimatedScrollHandler((event) => {
    y.set(event.contentOffset.y);
  });
  const own = Gesture.Native();
  const pinch = Gesture.Pinch()
    .onStart((event) => {
      cancelAnimation(x);
      held.set({ x: (x.get() + event.focalX) / zoom.get(), y: y.get() + event.focalY / zoom.get(), zoom: zoom.get() });
    })
    .onUpdate((event) => {
      const from = held.get();
      const to = Math.min(most, Math.max(1, from.zoom * event.scale));
      zoom.set(to);
      x.set(Math.min(size.get().width * (to - 1), Math.max(0, from.x * to - event.focalX)));
      scrollTo(list, 0, Math.max(0, from.y - event.focalY / to), false);
    })
    .onEnd(() => {
      if (zoom.get() < 1.03) {
        zoom.set(1);
        x.set(0);
      }
      scheduleOnRN(settled, zoom.get());
    });
  const aside = Gesture.Pan()
    .enabled(near && props.scrollEnabled !== false)
    .maxPointers(1)
    .simultaneousWithExternalGesture(own)
    .onStart(() => cancelAnimation(x))
    .onChange((event) => {
      x.set(Math.min(size.get().width * (zoom.get() - 1), Math.max(0, x.get() - event.changeX)));
    })
    .onEnd((event) => {
      x.set(withDecay({ velocity: -event.velocityX, clamp: [0, size.get().width * (zoom.get() - 1)] }));
    });

  const drawn = useAnimatedStyle(() => ({ transform: [{ translateX: -x.get() }, { scale: zoom.get() }] }));
  // Zoomed in, less of the list is in view, so its end needs this much more room to come up to the screen's.
  const spare = useAnimatedStyle(() => ({ height: size.get().height * (1 - 1 / zoom.get()) }));
  return (
    <GestureDetector gesture={Gesture.Simultaneous(pinch, aside)}>
      <View className="flex-1 overflow-hidden" onLayout={({ nativeEvent: { layout } }) => size.set({ width: layout.width, height: layout.height })}>
        <Animated.View style={[{ flex: 1, transformOrigin: "0% 0%" }, drawn]}>
          <GestureDetector gesture={own}>
            <Animated.FlatList
              {...props}
              ref={(made: FlatList<Item> | null) => {
                native.current = made;
                list(made);
              }}
              onScroll={scroll}
              ListFooterComponent={
                <>
                  {ListFooterComponent}
                  <Animated.View style={spare} />
                </>
              }
            />
          </GestureDetector>
        </Animated.View>
      </View>
    </GestureDetector>
  );
}
