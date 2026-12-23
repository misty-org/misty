import type { ComponentType, ReactElement, ReactNode } from "react";

export type ReactionPicker = ComponentType<{
  children?: ReactElement;
  anchor?: ReactNode;
  open?: boolean;
  onOpenChange?(open: boolean): void;
  onSelect(emoji: string): void;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
}>;

let provided: ReactionPicker | null = null;

export function provideReactionPicker(picker: ReactionPicker) {
  provided = picker;
}

export const reactionPicker = () => provided;
