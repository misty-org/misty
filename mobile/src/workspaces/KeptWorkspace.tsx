import { Notice } from "@misty/ui-native";
import { useDoing } from "@/model/asked";
import { useCurrentSpace } from "@/model/chat_store";
import { bringHere } from "@/model/workspace_store";
import type { Workspace } from "@/model/types";

/** Stands where a workspace is worked in, while it is only kept from a Space the person left. */
export function KeptWorkspace({ workspace, className }: { workspace: Workspace; className?: string }) {
  const space = useCurrentSpace();
  const { doing, problem, run } = useDoing();
  return (
    <Notice
      tone={problem ? "error" : "default"}
      message={problem ?? `This workspace was in ${workspace.leftSpace}. You can read it, or bring it into ${space?.name ?? "this Space"}.`}
      action={{ label: doing ? "Restoring" : "Restore", onPress: () => void (doing ? undefined : run("restore", () => bringHere(workspace))) }}
      className={className}
    />
  );
}
