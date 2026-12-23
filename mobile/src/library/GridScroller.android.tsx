import type { ReactNode } from "react";
import Animated, { scrollTo, useAnimatedRef, useAnimatedScrollHandler, type SharedValue } from "react-native-reanimated";

/** Android's scroll views go one way each, so a sheet scrolls down inside one that scrolls sideways. */
export function useGridScroller(x: SharedValue<number>, y: SharedValue<number>) {
  const across = useAnimatedRef<Animated.ScrollView>();
  const down = useAnimatedRef<Animated.ScrollView>();
  const onAcross = useAnimatedScrollHandler((event) => {
    x.set(event.contentOffset.x);
  });
  const onDown = useAnimatedScrollHandler((event) => {
    y.set(event.contentOffset.y);
  });
  const scrollGrid = (toX: number, toY: number) => {
    "worklet";
    scrollTo(across, toX, 0, false);
    scrollTo(down, 0, toY, false);
  };
  return { scrollGrid, scroller: { across, down, onAcross, onDown } };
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
      ref={scroller.across}
      horizontal
      overScrollMode="never"
      scrollEventThrottle={16}
      onScroll={scroller.onAcross}
      onScrollBeginDrag={onDrag}
      keyboardShouldPersistTaps="handled"
      style={{ flex: 1 }}
      contentContainerStyle={{ width }}
    >
      <Animated.ScrollView
        ref={scroller.down}
        overScrollMode="never"
        // It would be drawn at the sheet's far edge.
        showsVerticalScrollIndicator={false}
        scrollEventThrottle={16}
        onScroll={scroller.onDown}
        onScrollBeginDrag={onDrag}
        keyboardShouldPersistTaps="handled"
        contentContainerStyle={{ width, height }}
      >
        {children}
      </Animated.ScrollView>
    </Animated.ScrollView>
  );
}
