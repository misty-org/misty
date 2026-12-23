import { Text, useTouch } from "@misty/ui";
import { ArtifactsPage } from "@/features/spaces/artifacts/ArtifactsPage";

export function LibraryPage({ spaceId }: { spaceId: string }) {
  const touch = useTouch();
  const lead = touch ? undefined : (
    <Text size="page" weight="semibold">
      Library
    </Text>
  );
  return <ArtifactsPage spaceId={spaceId} lead={lead} />;
}
