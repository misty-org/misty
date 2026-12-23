import { useRef, type ReactNode } from "react";
import { View, type GestureResponderEvent, type StyleProp, type ViewStyle } from "react-native";

type Point = { x: number; y: number };

/** Something on a page that a finger drags. A finger that doesn't move taps it. */
export function DragSpot({
  label,
  style,
  onHeld,
  onMove,
  onDrop,
  onTap,
  children,
}: {
  label: string;
  style: StyleProp<ViewStyle>;
  onHeld: (on: boolean) => void;
  /** How far the finger has come, in points of the screen. One call at a time: only the last place counts. */
  onMove?: (by: Point) => unknown;
  onDrop?: (by: Point) => void;
  /** Where it was tapped, in its own points. */
  onTap?: (at: Point) => void;
  children?: ReactNode;
}) {
  const drag = useRef<{ from: Point; tap: Point; by: Point; moved: boolean; next?: Point; busy: boolean }>(undefined);
  const finger = ({ nativeEvent }: GestureResponderEvent) => ({ x: nativeEvent.pageX, y: nativeEvent.pageY });
  const move = async () => {
    const now = drag.current;
    if (!now || now.busy) return;
    now.busy = true;
    while (now.next) {
      const by = now.next;
      now.next = undefined;
      await onMove?.(by);
    }
    now.busy = false;
  };
  return (
    <View
      accessible
      accessibilityLabel={label}
      onStartShouldSetResponder={() => true}
      onResponderTerminationRequest={() => false}
      onResponderGrant={(event) => {
        const { locationX, locationY } = event.nativeEvent;
        drag.current = { from: finger(event), tap: { x: locationX, y: locationY }, by: { x: 0, y: 0 }, moved: false, busy: false };
        onHeld(true);
      }}
      onResponderMove={(event) => {
        const now = drag.current;
        if (!now) return;
        const to = finger(event);
        now.by = { x: to.x - now.from.x, y: to.y - now.from.y };
        now.moved ||= Math.abs(now.by.x) + Math.abs(now.by.y) > 4;
        if (!now.moved) return;
        now.next = now.by;
        void move();
      }}
      onResponderRelease={() => {
        const now = drag.current;
        drag.current = undefined;
        onHeld(false);
        if (now?.moved) onDrop?.(now.by);
        else if (now) onTap?.(now.tap);
      }}
      onResponderTerminate={() => {
        drag.current = undefined;
        onHeld(false);
      }}
      style={[{ position: "absolute" }, style]}
    >
      {children}
    </View>
  );
}
