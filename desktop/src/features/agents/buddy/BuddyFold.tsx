import type { ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { FoldChevron, Pressable, Surface, Text } from "@misty-ui/desktop";

/** A glyph and what it stands for, leading a row of Buddy's popover or a step of its setup. */
export function BuddyIconLabel({
  icon: Icon,
  heading = false,
  children,
}: {
  icon: LucideIcon;
  /** Names a whole step rather than one row. */
  heading?: boolean;
  children: ReactNode;
}) {
  return (
    <span className="inline-flex min-w-0 items-center gap-2">
      <Text bare tone="muted" className="flex shrink-0">
        <Icon aria-hidden />
      </Text>
      <Text
        size={heading ? "control" : "meta"}
        weight={heading ? "semibold" : undefined}
        tone={heading ? "bright" : "default"}
      >
        {children}
      </Text>
    </span>
  );
}

/** A part of Buddy's popover that folds away, with its state shown beside its name. */
export function BuddyFold({
  title,
  state,
  open,
  onOpenChange,
  children,
}: {
  title: string;
  state: ReactNode;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  children: ReactNode;
}) {
  return (
    <Surface tone="page" edge="hairline" radius="lg" className="flex flex-col gap-2.5 p-3">
      <Pressable
        aria-expanded={open}
        onClick={() => onOpenChange(!open)}
        className="flex w-full items-center justify-between gap-2"
      >
        <span className="inline-flex min-w-0 items-center gap-1.5">
          <Text bare tone="muted" className="flex shrink-0">
            <FoldChevron open={open} />
          </Text>
          <Text size="meta" weight="semibold" tone="bright">
            {title}
          </Text>
        </span>
        {state}
      </Pressable>
      {open ? <div className="flex flex-col gap-2.5 pt-0.5">{children}</div> : null}
    </Surface>
  );
}
