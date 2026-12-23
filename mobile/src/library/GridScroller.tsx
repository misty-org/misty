import type { ReactNode } from "react";
import Animated, { scrollTo, useAnimatedRef, useAnimatedScrollHandler, type SharedValue } from "react-native-reanimated";

/** Scrolls a sheet both ways, and keeps in `x` and `y` how far it is. Its `scrollGrid` is for the UI thread. */
export function useGridScroller(x: SharedValue<number>, y: SharedValue<number>) {
  const view = useAnimatedRef<Animated.ScrollView>();
  const onScroll = useAnimatedScrollHandler((event) => {
    x.set(event.contentOffset.x);
    y.set(event.contentOffset.y);
  });
  const scrollGrid = (toX: number, toY: number) => {
    "worklet";
    scrollTo(view, toX, toY, false);
  };
  return { scrollGrid, scroller: { view, onScroll } };
}

type GridScrollerProps = {
  scroller: ReturnType<typeof useGridScroller>["scroller"];
  width: number;
  height: number;
  onDrag: () => void;
  children: ReactNode;
};

export function GridScroller({ scroller, width, height, onDrag, children }: GridScrollerProps) {
  return (
    <Animated.ScrollView
      ref={scroller.view}
      bounces={false}
      directionalLockEnabled
      scrollEventThrottle={16}
      onScroll={scroller.onScroll}
      onScrollBeginDrag={onDrag}
      keyboardShouldPersistTaps="handled"
      style={{ flex: 1 }}
      contentContainerStyle={{ width, height }}
    >
      {children}
    </Animated.ScrollView>
  );
}
