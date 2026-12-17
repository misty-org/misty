import { createContext, type ReactNode } from "react";
import { cn, inwardSide, OverlaySideProvider, Surface } from "@misty/ui";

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
export function SidebarAccountBar(props: {
  side: "left" | "right";
  rail?: boolean;
  above?: ReactNode;
  children: ReactNode;
}) {
  const left = props.side === "left";
  if (props.rail)
    return (
      <div
        className={cn("relative flex", left ? "justify-start" : "justify-end")}
        data-misty-window-drag-block="true"
      >
        <div
          className={cn(
            "pointer-events-auto absolute bottom-[calc(var(--shell-status-height,0px)+var(--spacing))] flex max-h-[50vh] flex-col gap-1.5 overflow-y-auto group-data-sidebar-hidden/footer:hidden",
            left
              ? "right-2 left-[calc(var(--rail-w)+8px)]"
              : "left-2 right-[calc(var(--rail-w)+8px)]",
          )}
        >
          {props.above}
        </div>
      </div>
    );
  return (
    <div
      className={cn(
        "mb-[var(--shell-status-height,0px)] flex shrink-0 flex-col group-data-sidebar-hidden/footer:px-0",
        left ? "pl-[var(--rail-w)]" : "pr-[var(--rail-w)]",
      )}
    >
      <div
        className={cn(
          "relative flex min-w-0 flex-1 flex-col justify-end gap-1.5 pt-1.5 pb-3",
          "px-2 group-data-sidebar-hidden/footer:px-0 group-data-sidebar-hidden/footer:pb-1",
        )}
        data-misty-window-drag-block="true"
      >
        {props.above ? (
          <div className="pointer-events-auto absolute inset-x-2 bottom-full flex flex-col gap-1.5 group-data-sidebar-hidden/footer:hidden">
            {props.above}
          </div>
        ) : null}
        <Surface
          tone="page"
          radius="xl"
          edge="hairline"
          className="pointer-events-auto px-1.5 py-1.5 group-data-sidebar-hidden/footer:border-transparent group-data-sidebar-hidden/footer:bg-transparent group-data-sidebar-hidden/footer:px-0"
        >
          {props.children}
        </Surface>
      </div>
    </div>
  );
}
