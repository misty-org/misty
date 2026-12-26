import type { ReactNode } from "react";
import {
  CountMark,
  MenuIconSlot,
  NavGroupHeading,
  NavRow,
  NavRowLabel,
  RowActions,
  RowTools,
  type MenuIcon,
} from "@misty/ui";
import { chatSectionClass, sidebarMarkSlotClass } from "@/features/spaces/sidebar";
import { sidebarParts } from "./tasks_sidebar";

/** A place in the sidebar, as a channel stands in the Chats page's. */
export function PlaceRow({
  icon,
  label,
  current = false,
  count = 0,
  countLabel = "",
  bright,
  inset,
  menu,
  trailing,
  onClick,
  ...reorder
}: {
  icon: MenuIcon;
  label: string;
  current?: boolean;
  count?: number;
  /** What the count is of: "unread". */
  countLabel?: string;
  /** Something new waits in it. */
  bright?: boolean;
  /** Under the team it belongs to. */
  inset?: boolean;
  menu?(): ReactNode;
  trailing?: ReactNode;
  onClick(): void;
  "data-reorder-item"?: string;
  "data-reorder-handle"?: string;
  "aria-expanded"?: boolean;
}) {
  const { "aria-expanded": expanded, ...item } = reorder;
  return (
    <div {...item} className={inset ? "group/row pl-4" : "group/row"}>
      <NavRow
        current={current}
        aria-expanded={expanded}
        onClick={onClick}
        className="gap-(--ui-row-gap)"
      >
        <span className={sidebarMarkSlotClass}>
          <MenuIconSlot icon={icon} />
        </span>
        <NavRowLabel bright={current || bright} className="min-w-0 flex-1">
          {label}
        </NavRowLabel>
        {trailing}
        <CountMark count={count} label={`${count} ${countLabel}`} />
      </NavRow>
      {menu ? (
        <RowTools reveal="cover" ground="chrome">
          <RowActions label={`${label} actions`}>{menu}</RowActions>
        </RowTools>
      ) : null}
    </div>
  );
}

/** A part of the sidebar that folds away, as a category of channels does. */
export function PlaceSection({
  part,
  name,
  tools,
  children,
}: {
  part: string;
  name: string;
  /** What its heading offers on hover. */
  tools?: ReactNode;
  children: ReactNode;
}) {
  const open = sidebarParts.useOpen(part);
  return (
    <section aria-label={name} className={chatSectionClass}>
      <NavGroupHeading
        name={name}
        collapsible={{ open, onToggle: () => sidebarParts.toggle(part) }}
        className="group/row relative"
      >
        {tools ? <RowTools reveal="hover">{tools}</RowTools> : null}
      </NavGroupHeading>
      {open ? children : null}
    </section>
  );
}
