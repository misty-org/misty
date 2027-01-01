import { useRef, useState } from "react";
import type { NativeScrollEvent, NativeSyntheticEvent, ScrollViewInstance } from "react-native";

const nearEnd = 120;

/**
 * Keeps a chat at its end while it grows, unless the person reads further up. `mark` changes whenever something was
 * added. The props go on the ScrollView.
 */
export function useFollowing(mark: string) {
  const scroller = useRef<ScrollViewInstance>(null);
  const followed = useRef("");
  const atEnd = useRef(true);
  const [adding, setAdding] = useState(false);
  return {
    /** What comes next is shown, wherever the person reads. */
    follow: () => void (atEnd.current = true),
    /** Stays where it is, while the person goes somewhere else in it. */
    leave: () => void (atEnd.current = false),
    /** Keeps what is read in place while earlier messages come in above it. */
    hold: () => setAdding(true),
    scrollTo: (y: number) => scroller.current?.scrollTo({ y: Math.max(0, y), animated: true }),
    props: {
      ref: scroller,
      maintainVisibleContentPosition: adding ? { minIndexForVisible: 1 } : undefined,
      scrollEventThrottle: 64,
      onScroll: ({ nativeEvent: { contentOffset, contentSize, layoutMeasurement } }: NativeSyntheticEvent<NativeScrollEvent>) => {
        atEnd.current = contentSize.height - layoutMeasurement.height - contentOffset.y < nearEnd;
      },
      onLayout: () => {
        if (atEnd.current && followed.current) scroller.current?.scrollToEnd({ animated: false });
      },
      onContentSizeChange: () => {
        if (adding) setAdding(false);
        if (followed.current === mark) return;
        if (atEnd.current) scroller.current?.scrollToEnd({ animated: Boolean(followed.current) });
        followed.current = mark;
      },
    },
  };
}
