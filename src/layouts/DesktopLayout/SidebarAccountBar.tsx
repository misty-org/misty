import type { ReactNode } from "react";
import { cn, Surface } from "@misty/ui";

export function SidebarAccountBar(props: {
  side: "left" | "right";
  above?: ReactNode;
  children: ReactNode;
}) {
  const left = props.side === "left";
  return (
    <div
      className={cn(
        "flex shrink-0 flex-col",
        left
          ? "pl-[var(--pane-frame,calc(var(--spacing)*1.5))]"
          : "pr-[var(--pane-frame,calc(var(--spacing)*1.5))]",
      )}
    >
      <div
        className={cn(
          "flex min-w-0 flex-1 flex-col justify-end gap-1.5 pt-1.5 pb-3",
          left ? "pl-2 pr-2" : "pr-2 pl-2",
        )}
        data-misty-window-drag-block="true"
      >
        {props.above ? (
          <div className="pointer-events-auto flex flex-col gap-1.5">{props.above}</div>
        ) : null}
        <Surface
          tone="card"
          edge="hairline"
          radius="xl"
          className="pointer-events-auto px-1.5 py-1.5 shadow-sm"
        >
          {props.children}
        </Surface>
      </div>
    </div>
  );
}
