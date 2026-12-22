import { spaceArtifactsPath, useSpacesStore } from "@/features/spaces";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { pageContextKey, updatePageSpaceContext } from "./page_space_context";
import { useNavigationOwner } from "./shell_modes";
import { SpaceSwitcher } from "./SpaceSwitcher";

export function LibrarySpaceSwitcher({ spaceId }: { spaceId: string | null }) {
  const { account, profile, windowId } = useNavigationOwner();
  const spaces = useSpacesStore((s) => s.spaces);
  const value = spaceId ?? spaces[0]?.id ?? null;

  return (
    <SpaceSwitcher
      isolated
      side="left"
      value={value}
      onSelect={(next) => {
        if (account) {
          updatePageSpaceContext(pageContextKey(account, profile, windowId), {
            librarySpaceId: next,
          });
        }
        requestOpenRoute(next ? spaceArtifactsPath(next) : "/library");
      }}
    />
  );
}
