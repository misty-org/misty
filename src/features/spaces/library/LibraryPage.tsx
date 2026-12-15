import { Button, Text, useTouch } from "@misty/ui";
import { ArtifactsPage } from "@/features/spaces/artifacts/ArtifactsPage";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { requestOpenRoute } from "@/shared/lib/open_route";

export function LibraryPage({ spaceId }: { spaceId: string }) {
  const personal = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.is_personal,
  );
  const touch = useTouch();
  const lead =
    personal && !touch ? (
      <>
        <Text size="page" weight="semibold">
          Library
        </Text>
        <Button variant="quiet" onClick={() => requestOpenRoute("/home/library")}>
          My files
        </Button>
      </>
    ) : undefined;
  return <ArtifactsPage spaceId={spaceId} lead={lead} />;
}
