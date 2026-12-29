import type { SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { Faces } from "@/chats/Face";
import { nameTo, useJoined } from "./people";

/** Who works in a shared workspace, whoever is there now first. */
export function SharedFaces({ workspace, size }: { workspace: SharedWorkspace; size?: "xs" | "sm" }) {
  const joined = useJoined(workspace);
  return <Faces people={joined} size={size} label={`In this workspace: ${joined.map(nameTo).join(", ")}`} />;
}
