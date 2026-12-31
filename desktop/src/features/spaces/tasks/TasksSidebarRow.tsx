import type { ReactNode } from "react";
import {
  CountMark,
  FoldChevron,
  MenuIconSlot,
  NavGroupHeading,
  NavRow,
  NavRowEnd,
  NavRowLabel,
  RowActions,
  RowTools,
  Tooltip,
  type MenuIcon,
} from "@misty-ui/desktop";
import { chatSectionClass, sidebarMarkSlotClass } from "@/features/spaces/sidebar";
import { sidebarParts } from "./tasksSidebarHelpers";

/** A place in the sidebar, as a channel stands in the Chats page's. */
export function PlaceRow({
  icon,
  label,
  current = false,
  count = 0,
  countLabel = "",
  bright,
  inset,
  shortcut,
  menu,
  fold,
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
  /** The keys that go there, for its tooltip. */
  shortcut?: string;
  menu?(): ReactNode;
  /** Pressing it folds away what is under it (`aria-expanded`): an arrow right after its name. */
  fold?: boolean;
  onClick(): void;
  "data-reorder-item"?: string;
  "data-reorder-handle"?: string;
  "aria-expanded"?: boolean;
}) {
  const { "aria-expanded": expanded, ...item } = reorder;
  return (
    <div {...item} className={inset ? "group/row ms-6.5" : "group/row"}>
      <Tooltip content={shortcut ? `Go to ${label}` : ""} shortcut={shortcut} side="right">
        <NavRow
          compact
          current={current}
          aria-expanded={expanded}
          onClick={onClick}
          className="gap-(--ui-row-gap)"
        >
          <span className={sidebarMarkSlotClass}>
            <MenuIconSlot icon={icon} />
          </span>
          <NavRowLabel bright={current || bright} className="min-w-0">
            {label}
          </NavRowLabel>
          {fold ? <FoldChevron open={expanded} /> : null}
          <NavRowEnd>
            <CountMark count={count} label={`${count} ${countLabel}`} />
          </NavRowEnd>
        </NavRow>
      </Tooltip>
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
