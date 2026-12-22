import { createContext, type ReactNode } from "react";
import { inwardSide, OverlaySideProvider } from "@misty/ui";

// The same account island works in the scrollable rail and Team's expanded bar.
// The compact rail stacks active call and audio controls when the sidebar is collapsed.
export const RailAccountContext = createContext<{ call?: ReactNode } | null>(null);

export function RailAccount({
  children,
  call,
  side,
}: {
  children: ReactNode;
  call?: ReactNode;
  side: "left" | "right";
}) {
  return (
    <RailAccountContext.Provider value={{ call }}>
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
