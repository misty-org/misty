import type { ReactNode } from "react";
import { SidebarMigrationCard } from "@features/account/migrations";
import { SpaceInvitations } from "@features/spaces";

function SidebarHead({ children }: { children: ReactNode }) {
  return (
    <div
      className="flex h-(--ui-header) flex-none items-center gap-1.5 px-2"
      data-misty-window-drag-block="true"
    >
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

export function SpaceSidebarLayout({
  heading,
  conversationLabel = "Space conversations",
  places,
  children,
}: {
  heading?: ReactNode;
  conversationLabel?: string;
  places: ReactNode;
  children: ReactNode;
}) {
  return (
    <>
      {heading && <SidebarHead>{heading}</SidebarHead>}
      {places && (
        <nav
          className="flex flex-none flex-col gap-0.5 px-2 pt-2"
          aria-label="Places"
          data-misty-window-drag-block="true"
        >
          {places}
        </nav>
      )}
      <nav
        className="flex min-h-0 flex-1 flex-col overflow-hidden"
        aria-label={conversationLabel}
        data-misty-window-drag-block="true"
      >
        <div className="flex-none px-2 pt-1 empty:hidden">
          <SpaceInvitations />
        </div>
        {children}
      </nav>
      <SidebarMigrationCard surface="social" />
    </>
  );
}
