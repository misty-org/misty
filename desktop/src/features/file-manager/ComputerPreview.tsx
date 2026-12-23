import type { ReactNode } from "react";
import { EmptyState, ErrorState, Progress, Text } from "@misty/ui";
import { ComputerThumbnail } from "./ComputerThumbnail";
import { itemIcon } from "./FileItems";
import { formatBytes, isPictured } from "./format";
import type { FileItem } from "./model";
import { useTransfers } from "./transfers";
import type { Fetched } from "./use_fetched_file";

const PICTURE_PX = 512;

/** A small look at a file of another computer, made there, so nothing large is sent for it. */
export function ComputerGlance({ item }: { item: FileItem }) {
  const nothing = <EmptyState inline mark={itemIcon(item)} line="Open Quick Look to see it." />;
  if (!isPictured(item.name)) return nothing;
  return (
    <div className="grid size-full min-h-0 place-items-center p-2">
      <ComputerThumbnail
        item={item}
        size={PICTURE_PX}
        fallback={nothing}
        className="max-h-full max-w-full object-contain"
      />
    </div>
  );
}

/** The file on its way here, then what `children` makes of the copy. */
export function FetchedPreview({
  item,
  fetched,
  children,
}: {
  item: FileItem;
  fetched: Exclude<Fetched, { status: "idle" }>;
  children(url: string): ReactNode;
}) {
  const opId = fetched.status === "fetching" ? fetched.opId : "";
  const done = useTransfers((state) => (opId ? state.byId[opId]?.doneBytes : undefined) ?? 0);
  if (fetched.status === "ready") return children(fetched.url);
  if (fetched.status === "failed")
    return (
      <ErrorState
        inline
        title="This file couldn't be previewed"
        line={fetched.message}
        action={{ label: "Try again", variant: "secondary", onClick: fetched.retry }}
      />
    );
  const label = `Fetching ${item.name}`;
  return (
    <div className="grid size-full place-items-center p-6">
      <div className="flex w-64 max-w-full flex-col gap-2">
        <Text>{label}</Text>
        <Progress
          value={item.size > 0 ? Math.min(100, (done / item.size) * 100) : 0}
          aria-label={label}
        />
        <Text size="meta" tone="muted">
          {`${formatBytes(done)} of ${formatBytes(item.size)}`}
        </Text>
      </div>
    </div>
  );
}
