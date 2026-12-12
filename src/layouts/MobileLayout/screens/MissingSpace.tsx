import { EmptyState, ErrorState, PaneLoading } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces";

export function MissingSpace({ inline = false }: { inline?: boolean }) {
  const ready = useSpacesStore((state) => state.snapshotReady);
  const error = useSpacesStore((state) => state.error);
  if (ready) return <EmptyState inline={inline} title="Space isn’t available" />;
  if (error)
    return (
      <ErrorState
        inline={inline}
        title="Spaces couldn’t load"
        line={error}
        action={{
          label: "Try again",
          variant: "secondary",
          onClick: () =>
            void useSpacesStore
              .getState()
              .load({ force: true })
              .catch(() => undefined),
        }}
      />
    );
  return <PaneLoading label="Loading the Space" inline={inline} />;
}
