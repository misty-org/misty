import { useState, type MouseEvent } from "react";
import {
  Button,
  CollectionItems,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FramedBar,
  PaneLoading,
  SearchField,
  Text,
  type CollectionItem,
} from "@misty-ui/desktop";
import { FileNameIcon } from "@/features/file-access";
import { acceptsFile } from "@/features/spaces/artifacts/acceptsFile";
import {
  artifactKind,
  artifactKindNames,
  formatArtifactBytes,
  formatArtifactDate,
} from "./artifactKinds";
import type { Artifact } from "./artifactTypes";
import { useSpaceArtifacts } from "./useSpaceArtifacts";

export function ArtifactPickerDialog({
  spaceId,
  title,
  action = "Add",
  accept = [],
  multiple,
  most,
  onPick,
  onCancel,
}: {
  spaceId: string;
  title: string;
  action?: string;
  accept?: string[];
  multiple: boolean;
  most?: number;
  onPick(artifacts: Artifact[]): void;
  onCancel(): void;
}) {
  const { artifacts, loaded, error, retry } = useSpaceArtifacts(spaceId);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const needle = query.trim().toLocaleLowerCase();
  // A chat can only point at what everyone in it can open.
  const fits = artifacts.filter(
    (artifact) =>
      artifact.open === true &&
      !artifact.notebook &&
      acceptsFile(accept, artifact.mime, artifact.name) &&
      (!needle || artifact.name.toLocaleLowerCase().includes(needle)),
  );
  const limit = multiple ? (most ?? Number.POSITIVE_INFINITY) : 1;
  const chosen = artifacts.filter((artifact) => picked.includes(artifact.id));

  const toggle = (id: string) =>
    setPicked((current) =>
      current.includes(id)
        ? current.filter((each) => each !== id)
        : limit === 1
          ? [id]
          : current.length < limit
            ? [...current, id]
            : current,
    );

  const items: CollectionItem[] = fits.map((artifact) => ({
    id: artifact.id,
    title: artifact.name,
    icon: <FileNameIcon name={artifact.name} />,
    category: artifactKindNames[artifactKind(artifact)],
    updated: formatArtifactDate(artifact.updated_at),
    updatedAt: artifact.updated_at,
    metadata: { Size: formatArtifactBytes(artifact.size) },
    sortValues: { Size: artifact.size },
    selectable: true,
    onOpen: () => onPick([artifact]),
  }));

  const body = !loaded ? (
    error ? (
      <ErrorState
        title="The artifacts couldn't load"
        line={error}
        action={{ label: "Try again", variant: "secondary", onClick: retry }}
      />
    ) : (
      <PaneLoading label="Loading artifacts" inline />
    )
  ) : !artifacts.length ? (
    <EmptyState title="No artifacts yet" line="What this Space's agents make shows up here." />
  ) : !items.length ? (
    <EmptyState title="Nothing matches" line="Try another search." />
  ) : (
    <CollectionItems
      view="list"
      listIcons="inline"
      items={items}
      categoryLabel="Kind"
      fields={["Size"]}
      showLastActivity
      selectedIds={picked}
      onSelect={(_event: MouseEvent, id: string) => toggle(id)}
    />
  );

  return (
    <Dialog open onOpenChange={(open) => !open && onCancel()}>
      <DialogContent
        size="xl"
        layout="scroll"
        tone="page"
        aria-describedby={undefined}
        className="h-[min(--spacing(160),calc(100dvh-var(--spacing)*16))]"
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <FramedBar
          size="tools"
          start={
            <SearchField
              aria-label="Search artifacts"
              placeholder="Search artifacts"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
            />
          }
        />
        <DialogBody>{body}</DialogBody>
        <DialogFooter className="px-6 pb-5 pt-3">
          {chosen.length > 1 ? (
            <Text tone="muted" className="mr-auto">
              {`${chosen.length} picked`}
            </Text>
          ) : null}
          <Button variant="quiet" onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!chosen.length} onClick={() => onPick(chosen)}>
            {action}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
