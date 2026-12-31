import { ArrowLeft } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  Checkbox,
  EmptyState,
  ErrorState,
  IconButton,
  ListRow,
  PaneLoading,
  Text,
} from "@misty-ui/desktop";
import {
  disk,
  EmbeddedUniversalPreview,
  FileNameIcon,
  insideUrl,
  previewKind,
  type ArchiveItem,
  type ArchiveLook,
  type PreviewText,
} from "@/features/file-access";
import { archiveTree, folderAbove, type ArchiveRow } from "@misty/work/files/archiveTree";
import { mimeFromName } from "@/features/file-manager/inspector/fileMime";
import { countText, formatBytes, formatDate, messageOf } from "@/features/file-manager/format";
import { newOpId } from "@/features/file-manager/useOperations";

const HEAD_BYTES = 256 * 1024;
const SHOWN_MOST = 500;
const STREAMED = new Set(["image", "video", "audio", "pdf"]);

type Loaded<T> =
  { status: "loading" } | { status: "failed"; message: string } | { status: "ready"; value: T };

function useLook(path: string, stamp: number, attempt: number): Loaded<ArchiveLook> {
  const [look, setLook] = useState<Loaded<ArchiveLook>>({ status: "loading" });
  useEffect(() => {
    let live = true;
    const opId = newOpId();
    setLook({ status: "loading" });
    void disk
      .lookInside(path, opId)
      .then(
        (value) => live && setLook({ status: "ready", value }),
        (cause) =>
          live &&
          setLook({ status: "failed", message: messageOf(cause, "The archive couldn't be read.") }),
      )
      .finally(() => {
        live = false;
      });
    return () => {
      if (live) void disk.cancel(opId).catch(() => undefined);
      live = false;
    };
  }, [path, stamp, attempt]);
  return look;
}

function InsidePreview({
  archive,
  item,
  stamp,
}: {
  archive: string;
  item: ArchiveItem;
  stamp: number;
}) {
  const name = item.path.slice(item.path.lastIndexOf("/") + 1);
  const mime = mimeFromName(name);
  const streamed = STREAMED.has(previewKind(name, mime));
  const closed = item.locked
    ? "It's locked with a password, which Files can't open."
    : item.kind === "link"
      ? "It's a link to another item."
      : "";
  const [head, setHead] = useState<Loaded<PreviewText | undefined>>({ status: "loading" });
  useEffect(() => {
    if (closed || streamed) return;
    let live = true;
    setHead({ status: "loading" });
    void disk.headInside(archive, item.path, HEAD_BYTES).then(
      (got) =>
        live &&
        setHead({
          status: "ready",
          value: got.binary ? undefined : { text: got.text, truncated: got.truncated },
        }),
      (cause) =>
        live &&
        setHead({ status: "failed", message: messageOf(cause, "The file couldn't be read.") }),
    );
    return () => {
      live = false;
    };
  }, [archive, item.path, stamp, streamed, closed]);
  if (closed) return <EmptyState title="No preview" line={closed} explain />;
  if (!streamed && head.status === "loading") return <PaneLoading label={`Opening ${name}`} />;
  if (!streamed && head.status === "failed")
    return <ErrorState inline title="This file couldn't be previewed" line={head.message} />;
  if (!streamed && head.status === "ready" && !head.value)
    return <EmptyState title="No preview" line="Extract it to open it." explain />;
  return (
    <EmbeddedUniversalPreview
      name={name}
      mimeType={mime}
      url={streamed ? insideUrl(archive, item.path, stamp) : ""}
      text={!streamed && head.status === "ready" ? head.value : undefined}
    />
  );
}

const about = ({ item, folder }: ArchiveRow) =>
  [
    folder ? "" : item?.kind === "link" ? "Link" : item ? formatBytes(item.size) : "",
    item?.modifiedMs ? formatDate(item.modifiedMs) : "",
    item?.locked ? "Locked with a password" : "",
  ]
    .filter(Boolean)
    .join(", ");

const missing = (look: ArchiveLook) =>
  [
    look.cut ? "There is more in this archive than is listed." : "",
    look.leftOut
      ? `${countText(look.leftOut)} that Files won't unpack ${look.leftOut === 1 ? "isn't" : "aren't"} listed.`
      : "",
  ]
    .filter(Boolean)
    .join(" ");

/** What an archive holds, folder by folder, without unpacking it. */
export function ArchiveView({
  path,
  stamp,
  picked,
  onPick,
}: {
  path: string;
  /** Changes when the archive does, so it is read again. */
  stamp: number;
  /** The items to extract, by their place in the archive. Left out where nothing can be picked. */
  picked?: ReadonlySet<string>;
  onPick?(path: string, on: boolean): void;
}) {
  const [attempt, setAttempt] = useState(0);
  const look = useLook(path, stamp, attempt);
  const [folder, setFolder] = useState("");
  const [open, setOpen] = useState<ArchiveItem | null>(null);
  const items = look.status === "ready" ? look.value.items : null;
  const tree = useMemo(() => archiveTree(items ?? []), [items]);
  useEffect(() => {
    setFolder("");
    setOpen(null);
  }, [items]);

  if (look.status === "loading") return <PaneLoading label="Looking inside" />;
  if (look.status === "failed")
    return (
      <ErrorState
        inline
        title="This archive couldn't be opened"
        line={look.message}
        action={{
          label: "Try again",
          variant: "secondary",
          onClick: () => setAttempt((count) => count + 1),
        }}
      />
    );
  const note = missing(look.value);
  const rows = tree.get(folder) ?? [];
  const covered = [...(picked ?? [])].some((each) => `${folder}/`.startsWith(`${each}/`));
  const at = open?.path ?? folder;
  const back = () => (open ? setOpen(null) : setFolder(folderAbove(folder)));
  return (
    <div className="flex size-full min-h-0 flex-col gap-2 p-3">
      {at ? (
        <div className="flex min-w-0 items-center gap-2">
          <IconButton label="Back to the folder above" onClick={back}>
            <ArrowLeft />
          </IconButton>
          <Text>{at}</Text>
        </div>
      ) : null}
      {open ? (
        <div className="relative min-h-64 flex-1">
          <InsidePreview key={open.path} archive={path} item={open} stamp={stamp} />
        </div>
      ) : (
        <div className="min-h-0 flex-1 overflow-y-auto">
          {rows.length ? (
            <ul className="m-0 grid list-none gap-0.5 p-0" aria-label="In the archive">
              {rows.slice(0, SHOWN_MOST).map((row) => (
                <li key={row.path}>
                  <ListRow
                    label={row.name}
                    leading={<FileNameIcon name={row.name} kind={row.folder ? "folder" : "file"} />}
                    description={about(row) || undefined}
                    trailing={
                      picked && onPick ? (
                        <Checkbox
                          aria-label={`Extract ${row.name}`}
                          checked={covered || picked.has(row.path)}
                          disabled={covered}
                          onCheckedChange={(on) => onPick(row.path, on === true)}
                        />
                      ) : undefined
                    }
                    onOpen={() =>
                      row.folder ? setFolder(row.path) : row.item && setOpen(row.item)
                    }
                  />
                </li>
              ))}
            </ul>
          ) : (
            <EmptyState inline line={folder ? "This folder is empty." : "This archive is empty."} />
          )}
          {rows.length > SHOWN_MOST ? (
            <Text size="meta" tone="muted" wrap>
              {`The first ${SHOWN_MOST} of ${countText(rows.length)} are shown.`}
            </Text>
          ) : null}
        </div>
      )}
      {note ? (
        <Text size="meta" tone="muted" wrap>
          {note}
        </Text>
      ) : null}
    </div>
  );
}
