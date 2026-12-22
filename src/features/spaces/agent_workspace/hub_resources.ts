import { useSpaceResource } from "@/features/spaces/api/space_resource";

import { hubAPI, type SpaceHub } from "./hub_api";

const hubPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/core`;
const loadHub = (spaceId: string) => hubAPI.get(spaceId);
export function useSpaceHub(spaceId: string) {
  return useSpaceResource<SpaceHub>(spaceId ? hubPath(spaceId) : null, () => loadHub(spaceId));
}
