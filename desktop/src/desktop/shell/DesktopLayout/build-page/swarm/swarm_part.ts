import { create } from "zustand";
import { useSidePanel } from "@/features/agents";

export type SwarmView = "plan" | "asks" | "notes" | "result" | "settings";

/** The part of the Swarm tool that shows, so a line in the chat can open it at the right one. */
export const useSwarmView = create<{ view: SwarmView }>(() => ({ view: "plan" }));

export function openSwarmTool(view: SwarmView): void {
  useSwarmView.setState({ view });
  useSidePanel.getState().open("swarm");
}
