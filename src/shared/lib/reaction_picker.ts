import type { ComponentType, ReactElement, ReactNode } from "react";

export type ReactionPicker = ComponentType<{
  children?: ReactElement;
  anchor?: ReactNode;
  open?: boolean;
  onOpenChange?(open: boolean): void;
  onSelect(emoji: string): void;
}>;

let provided: ReactionPicker | null = null;

export function provideReactionPicker(picker: ReactionPicker) {
  provided = picker;
}

export const reactionPicker = () => provided;
