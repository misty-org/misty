import { useState, type PointerEvent } from "react";

export function useChannelHover() {
  const [hovered, setHovered] = useState(false);
  return {
    hovered,
    events: {
      "data-touch-hover": hovered ? "" : undefined,
      onPointerEnter(event: PointerEvent) {
        if (event.pointerType !== "touch") setHovered(true);
      },
      onPointerLeave: () => setHovered(false),
      onPointerCancel: () => setHovered(false),
    },
  };
}
