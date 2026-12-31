import type { ReactNode } from "react";
import { FramedBar, FramedPage, type FramedPageColumn } from "@misty-ui/desktop";

/** A page of the Tasks page that isn't a list of tasks: its header, then what it holds. */
export function PlaceFrame({
  label,
  toolbar,
  end,
  fill = false,
  children,
}: {
  label: string;
  toolbar: ReactNode[];
  end?: FramedPageColumn | null;
  /** What it holds scrolls by itself, as a board does. */
  fill?: boolean;
  children: ReactNode;
}) {
  return (
    <FramedPage autoSaveId="tasks" toolbar={toolbar} end={end ?? null}>
      <main
        aria-label={label}
        className={
          fill
            ? "flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
            : "min-h-0 min-w-0 flex-1 overflow-y-auto"
        }
      >
        {children}
      </main>
    </FramedPage>
  );
}

/** The column that task overview and management pages stand in. */
export const PlaceColumn = ({ children }: { children: ReactNode }) => (
  <div className="flex w-full flex-col gap-8 px-(--ui-page-inset) pt-6 pb-16">{children}</div>
);

/** The second bar of a page, for its tabs and what arranges it. */
export const PlaceBar = ({ start, children }: { start?: ReactNode; children?: ReactNode }) => (
  <FramedBar key="tools" size="tools" start={start}>
    {children}
  </FramedBar>
);
