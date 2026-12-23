import { createContext, type ReactNode } from "react";
import { inwardSide, OverlaySideProvider } from "@misty/ui";

// The same account island works in the scrollable rail and Team's expanded bar.
export const RailAccountContext = createContext(false);

export function RailAccount({ children, side }: { children: ReactNode; side: "left" | "right" }) {
  return (
    <RailAccountContext.Provider value={true}>
      <div
        data-rail-account=""
        data-misty-window-drag-block="true"
        className="pointer-events-auto flex shrink-0 justify-center"
      >
        <OverlaySideProvider value={inwardSide[side]}>{children}</OverlaySideProvider>
      </div>
    </RailAccountContext.Provider>
  );
}
