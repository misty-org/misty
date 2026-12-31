import { useUserStore } from "@/features/account/core";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import type { Artifact } from "./artifactTypes";

export function useArtifactManage(
  spaceId: string,
): (artifact: Pick<Artifact, "created_by">) => boolean {
  const space = useSpacesStore((state) => state.spaces.find((each) => each.id === spaceId));
  const me = useUserStore((state) => state.me?.id ?? "");
  const manages = spaceCan(space, "artifacts.manage");
  return (artifact) => manages || (me !== "" && artifact.created_by === me);
}
