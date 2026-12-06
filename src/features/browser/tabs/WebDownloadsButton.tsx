import { Download, FolderOpen, Pause, X } from "lucide-react";
import { useEffect } from "react";
import {
  Button,
  EmptyState,
  ErrorState,
  IconButton,
  ListRow,
  ListRowSkeleton,
  MenuItem,
  notify,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  ProgressPill,
  RingMeter,
  RowGroup,
  RowTools,
} from "@misty/ui";
import {
  clearDownloads,
  downloadShare,
  downloadsRunning,
  followWebDownloads,
  loadWebDownloads,
  openDownload,
  pauseDownload,
  resumeDownload,
  stopDownload,
  useWebDownloads,
  type WebDownload,
} from "./web_downloads";

function where(item: WebDownload, spaceName: (id: string) => string) {
  if (item.state === "failed") return item.error || "Failed";
  if (item.state === "interrupted") return "Stopped when Misty quit";
  if (item.state === "stopped") return "Stopped";
  if (item.state === "finished" && !item.exists) return "Moved or deleted";
  return item.spaceId ? `${spaceName(item.spaceId)} › Downloads` : "Downloads on this computer";
}

const act = (work: () => Promise<unknown>, failed: string) =>
  void work().catch((reason: unknown) =>
    notify({ message: typeof reason === "string" && reason ? reason : failed, tone: "error" }),
  );

function DownloadControls({ item }: { item: WebDownload }) {
  const name = item.fileName || "This download";
  return (
    <RowTools>
      {item.state === "paused" ? (
        <Button
          variant="get"
          size="sm"
          widthOf={["Resume"]}
          onClick={() => act(() => resumeDownload(item.id), `${name} couldn't carry on downloading.`)}
        >
          Resume
        </Button>
      ) : (
        <>
          <ProgressPill
            value={downloadShare(item)}
            label={`Downloading ${name}`}
            size="sm"
            widthOf={["Resume"]}
          />
          <IconButton
            label="Pause download"
            onClick={() => act(() => pauseDownload(item.id), `${name} couldn't be paused.`)}
          >
            <Pause />
          </IconButton>
        </>
      )}
      <IconButton
        label="Stop download"
        onClick={() => act(() => stopDownload(item.id), `${name} couldn't be stopped.`)}
      >
        <X />
      </IconButton>
    </RowTools>
  );
}

const active = (item: WebDownload) => item.state === "in_progress" || item.state === "paused";

export function WebDownloadsButton(props: {
  spaceName(id: string): string;
  onShowFiles(spaceId: string): void;
}) {
  const { items, loaded, failed } = useWebDownloads();
  const running = downloadsRunning(items);
  useEffect(() => followWebDownloads(), []);
  const recent = items.slice(0, 8);
  const lastSpace = recent.find((item) => item.spaceId)?.spaceId ?? "";

  return (
    <Popover>
      <PopoverTrigger asChild>
        <IconButton label={running ? `Downloads, ${running} in progress` : "Downloads"}>
          {running ? <RingMeter /> : <Download />}
        </IconButton>
      </PopoverTrigger>
      <PopoverContent kind="panel" size="lg" align="end">
        <PopoverHeader title="Downloads" close />
        <PopoverBody>
          {!loaded ? (
            <ListRowSkeleton label="Downloads" rows={3} lines={2} state />
          ) : failed ? (
            <ErrorState
              inline
              title="Downloads couldn't load"
              action={{
                label: "Try again",
                variant: "secondary",
                onClick: () => void loadWebDownloads(),
              }}
            />
          ) : !recent.length ? (
            <EmptyState inline title="No downloads yet" />
          ) : (
            <RowGroup>
              {recent.map((item) => (
                <ListRow
                  key={item.id}
                  label={item.fileName || item.url}
                  description={where(item, props.spaceName)}
                  trailing={active(item) ? <DownloadControls item={item} /> : undefined}
                  state={
                    active(item)
                      ? undefined
                      : item.state === "failed"
                        ? { kind: "failed" }
                        : { kind: "time", at: item.finishedAt ?? item.startedAt }
                  }
                  disabled={!active(item) && (item.state !== "finished" || !item.exists)}
                  onOpen={
                    item.state === "finished" && item.exists
                      ? () => void openDownload(item.id).catch(() => undefined)
                      : undefined
                  }
                  menu={
                    item.spaceId && item.exists ? (
                      <MenuItem
                        icon={FolderOpen}
                        label="Show in Files"
                        onSelect={() => props.onShowFiles(item.spaceId)}
                      />
                    ) : undefined
                  }
                />
              ))}
            </RowGroup>
          )}
        </PopoverBody>
        {recent.length ? (
          <PopoverActions>
            <Button variant="quiet" onClick={() => void clearDownloads()}>
              Clear list
            </Button>
            {lastSpace ? (
              <Button onClick={() => props.onShowFiles(lastSpace)}>Show in Files</Button>
            ) : null}
          </PopoverActions>
        ) : null}
      </PopoverContent>
    </Popover>
  );
}
