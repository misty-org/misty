import { create } from "zustand";
import { useSidePanel } from "@/features/agents";

export type MachinePart = "now" | "terminal" | "screen" | "previews" | "setup";

/** The part of the Machine tool that shows, so a line in the chat can open it at the right one. */
export const useMachinePart = create<{ part: MachinePart }>(() => ({ part: "now" }));

export function openMachineTool(part: MachinePart): void {
  useMachinePart.setState({ part });
  useSidePanel.getState().open("machine");
}
