import { type ReactNode } from "react";
import { inwardSide, OverlaySideProvider } from "@misty-ui/desktop";

export function RailAccount({ children, side }: { children: ReactNode; side: "left" | "right" }) {
  return (
      <div
        data-rail-account=""
        data-misty-window-drag-block="true"
        className="pointer-events-auto flex shrink-0 justify-center"
      >
        <OverlaySideProvider value={inwardSide[side]}>{children}</OverlaySideProvider>
      </div>
  );
}
