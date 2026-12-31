import { Notice } from "@misty-ui/mobile";
import { useDoing } from "@/model/asked";
import { useCurrentSpace } from "@/model/chatStore";
import { bringHere } from "@/model/workspaceStore";
import type { Workspace } from "@/model/types";

/** Stands where a workspace is worked in, while it is only kept from a Space the person left. */
export function KeptWorkspace({
  workspace,
  className,
}: {
  workspace: Workspace;
  className?: string;
}) {
  const space = useCurrentSpace();
  const { doing, problem, run } = useDoing();
  return (
    <Notice
      tone={problem ? "error" : "default"}
      message={
        problem ??
        `This workspace was in ${workspace.leftSpace}. You can read it, or bring it into ${space?.name ?? "this Space"}.`
      }
      action={{
        label: doing ? "Restoring" : "Restore",
        onPress: () => void (doing ? undefined : run("restore", () => bringHere(workspace))),
      }}
      className={className}
    />
  );
}
