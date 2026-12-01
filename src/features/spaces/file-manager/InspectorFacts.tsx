// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
import { useEffect, useState } from "react";
import { InlineLink, type PropertyListItem } from "@misty/ui";
import { captionsApi, disk, sourcesApi, type Media, type SourceCopy } from "@/features/files";
import { countText, formatDate, isPictured } from "./format";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { type FileItem } from "./model";

export function lengthOf(ms: number) {
  const seconds = Math.round(ms / 1000);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = String(seconds % 60).padStart(2, "0");
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

export function useMedia(item: FileItem, settled: boolean) {
  const [media, setMedia] = useState<Media | null>(null);
  const source = item.source;
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    setMedia(null);
    if (!settled || item.folder || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? disk.media(source.entry.path)
        : source.kind === "source"
          ? sourcesApi.media(source.source, source.stat.path)
          : null;
    void asked?.then(
      (found) => live && setMedia(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder]);
  return media;
}

export function useCopies(item: FileItem, settled: boolean) {
  const [copies, setCopies] = useState<SourceCopy[]>([]);
  const source = item.source;
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    setCopies([]);
    if (!settled || item.folder || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? sourcesApi.copiesOf(source.entry.path)
        : source.kind === "source"
          ? sourcesApi.copiesOf(source.stat.path, source.source)
          : null;
    void asked?.then(
      (found) => live && setCopies(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder]);
  return copies;
}

export function useLabels(item: FileItem, settled: boolean) {
  const [labels, setLabels] = useState<string[]>([]);
  const source = item.source;
  const pictured = isPictured(item.name);
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    setLabels([]);
    if (!settled || item.folder || !pictured || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? sourcesApi.pictureLabels(source.entry.path)
        : source.kind === "source"
          ? sourcesApi.pictureLabels(source.stat.path, source.source)
          : null;
    void asked?.then(
      (found) => live && setLabels(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder, pictured]);
  return labels;
}

export function useCaption(item: FileItem, settled: boolean) {
  const [caption, setCaption] = useState<string | null>(null);
  const source = item.source;
  const pictured = isPictured(item.name);
  const key =
    source.kind === "disk"
      ? source.entry.path
      : source.kind === "source"
        ? `${source.source}:${source.stat.path}`
        : "";
  useEffect(() => {
    setCaption(null);
    if (!settled || item.folder || !pictured || !key) return;
    let live = true;
    const asked =
      source.kind === "disk"
        ? captionsApi.caption(source.entry.path)
        : source.kind === "source"
          ? captionsApi.caption(source.stat.path, source.source)
          : null;
    void asked?.then(
      (found) => live && setCaption(found),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, settled, item.folder, pictured]);
  return caption;
}

export function captionRows(caption: string | null): PropertyListItem[] {
  if (!caption) return [];
  return [{ label: "Description", value: caption[0].toUpperCase() + caption.slice(1) }];
}

export function labelRows(labels: string[]): PropertyListItem[] {
  if (!labels.length) return [];
  const [first, ...rest] = labels;
  return [{ label: "Shows", value: [first[0].toUpperCase() + first.slice(1), ...rest].join(", ") }];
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

export function mediaRows(media: Media | null, known: boolean): PropertyListItem[] {
  if (!media) return [];
  const rows: PropertyListItem[] = [];
  if (media.takenAt) rows.push({ label: "Taken", value: formatDate(media.takenAt) });
  if (media.camera) rows.push({ label: "Camera", value: media.camera });
  if (media.lens) rows.push({ label: "Lens", value: media.lens });
  const exposure = [
    media.aperture ? `ƒ/${media.aperture.toFixed(1)}` : "",
    media.exposure ?? "",
    media.iso ? `ISO ${media.iso}` : "",
    media.focalLength ? `${Math.round(media.focalLength)} mm` : "",
  ].filter(Boolean);
  if (exposure.length) rows.push({ label: "Exposure", value: exposure.join(", ") });
  if (media.latitude !== undefined && media.longitude !== undefined) {
    const where = `${media.latitude.toFixed(5)}, ${media.longitude.toFixed(5)}`;
    rows.push({
      label: "Location",
      value: (
        <InlineLink
          onClick={() =>
            void openExternalLink(
              `https://www.google.com/maps/search/?api=1&query=${media.latitude},${media.longitude}`,
            ).catch(() => undefined)
          }
        >
          {where}
        </InlineLink>
      ),
    });
  }
  if (!known && media.width && media.height)
    rows.push({ label: "Dimensions", value: `${media.width} × ${media.height}` });
  if (media.durationMs) rows.push({ label: "Length", value: lengthOf(media.durationMs) });
  if (media.title) rows.push({ label: "Title", value: media.title });
  if (media.artist) rows.push({ label: "Artist", value: media.artist });
  if (media.album) rows.push({ label: "Album", value: media.album });
  if (media.genre) rows.push({ label: "Genre", value: media.genre });
  if (media.year) rows.push({ label: "Year", value: String(media.year) });
  const sound = [
    media.codec ?? "",
    media.bitrateKbps ? `${media.bitrateKbps} kb/s` : "",
    media.sampleRate ? `${(media.sampleRate / 1000).toFixed(1)} kHz` : "",
    media.channels === 1 ? "mono" : media.channels === 2 ? "stereo" : "",
  ].filter(Boolean);
  if (sound.length) rows.push({ label: "Encoding", value: sound.join(", ") });
  if (media.format) rows.push({ label: "Format", value: media.format });
  return rows;
}
