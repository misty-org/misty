import { Text, useTouch } from "@misty/ui";
import { ArtifactsPage } from "@/features/spaces/artifacts/ArtifactsPage";
import { librarySpaceSwitcherPort } from "@/features/spaces/overview/section_ports";

export function LibraryPage({ spaceId }: { spaceId: string }) {
  const touch = useTouch();
  const Switcher = !touch ? librarySpaceSwitcherPort.maybe() : undefined;
  const lead = !touch ? (
    Switcher ? (
      <Switcher spaceId={spaceId} />
    ) : (
      <Text size="page" weight="semibold">
        Library
      </Text>
    )
  ) : undefined;
  return <ArtifactsPage spaceId={spaceId} lead={lead} />;
}
