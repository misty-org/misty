import { type ReactNode } from "react";
import { inwardSide, OverlaySideProvider } from "@misty-ui/desktop";
import { RailAccountContext } from "./railAccountContext";

export { RailAccountContext };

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
