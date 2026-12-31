// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { useEffect, useState } from "react";
import { InlineLink, type PropertyListItem } from "@misty-ui/desktop";
import { mapLink, mediaFacts } from "@misty/work/files/mediaFacts";
import { disk, sourcesAPI, type Media, type SourceCopy } from "@/features/file-access";
import { countText, formatDate } from "@/features/file-manager/format";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { isOnlineOnly, type FileItem } from "@/features/file-manager/model";

/** The facts stay until newer ones land; `stamp` changes when the item may have. */
export function useMedia(item: FileItem, settled: boolean, stamp: string) {
  const [media, setMedia] = useState<Media | null>(null);
  const source = item.source;
  const online = isOnlineOnly(item);
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    if (!settled || item.folder || online || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? disk.media(source.entry.path)
        : source.kind === "source"
          ? sourcesAPI.media(source.source, source.stat.path)
          : null;
    void asked?.then(
      (found) => live && setMedia(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder, online, stamp]);
  return media;
}

export function useCopies(item: FileItem, settled: boolean, stamp: string) {
  const [copies, setCopies] = useState<SourceCopy[]>([]);
  const source = item.source;
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    if (!settled || item.folder || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? sourcesAPI.copiesOf(source.entry.path)
        : source.kind === "source"
          ? sourcesAPI.copiesOf(source.stat.path, source.source)
          : null;
    void asked?.then(
      (found) => live && setCopies(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder, stamp]);
  return copies;
}

export function copyRows(copies: SourceCopy[]): PropertyListItem[] {
  if (!copies.length) return [];
  const places = [...new Set(copies.map((copy) => copy.sourceName))];
  return [
    {
      label: "Other copies",
      value: `${countText(copies.length, "copy", "copies")} in ${places.join(", ")}`,
    },
  ];
}

export const mediaRows = (media: Media | null, known: boolean): PropertyListItem[] =>
  mediaFacts(media, known, formatDate).map(({ label, value, place }) => ({
    label,
    value: place ? (
      <InlineLink onClick={() => void openExternalLink(mapLink(place)).catch(() => undefined)}>
        {value}
      </InlineLink>
    ) : (
      value
    ),
  }));
