import { useEffect, useState } from "react";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { coverKind, coverTheme } from "@/features/spaces/artifacts/artifactCovers";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";

/** Twice the width of a page's column, so it is sharp on every screen. */
const WIDTH = 1416;
const HEIGHT = 520;
const KEPT = 24;

const drawn = new Map<string, Promise<string | null>>();

async function picture(artifact: Artifact): Promise<Blob | null> {
  const kind = coverKind(artifact);
  if (!kind || !["sheets", "slides", "whiteboard", "image"].includes(kind)) return null;
  const blob = await artifactsAPI.content(artifact.space_id, artifact.id, artifact.current_version);
  if (kind === "image") return blob;
  if (kind === "whiteboard") return whiteboard(blob);
  const bytes = new Uint8Array(await blob.arrayBuffer());
  if (kind === "slides")
    return (await import("@misty-ui/desktop/slides/cover")).renderSlidesCover(bytes, WIDTH);
  const ending = /\.([^.]+)$/.exec(artifact.name)?.[1]?.toLowerCase() ?? "xlsx";
  return (await import("@misty-ui/desktop/sheets/cover")).renderSheetsCover(
    bytes,
    WIDTH,
    HEIGHT,
    ending,
  );
}

async function whiteboard(blob: Blob): Promise<Blob | null> {
  const board = JSON.parse(await blob.text()) as {
    elements?: { isDeleted?: boolean }[];
    files?: unknown;
  };
  const elements = (board.elements ?? []).filter((element) => element && !element.isDeleted);
  if (!elements.length) return null;
  const { exportToBlob } = await import("@excalidraw/excalidraw");
  return exportToBlob({
    elements: elements as unknown as Parameters<typeof exportToBlob>[0]["elements"],
    files: (board.files ?? null) as Parameters<typeof exportToBlob>[0]["files"],
    appState: { exportBackground: false, exportWithDarkMode: coverTheme() === "dark" },
    maxWidthOrHeight: WIDTH,
    exportPadding: 24,
    mimeType: "image/png",
  });
}

function pictureOf(artifact: Artifact): Promise<string | null> {
  const key = `${artifact.id}:${artifact.current_version}:${coverTheme()}`;
  let url = drawn.get(key);
  if (!url) {
    url = picture(artifact).then((blob) => blob && URL.createObjectURL(blob));
    url.catch(() => drawn.delete(key));
    drawn.set(key, url);
    for (const [old, was] of drawn) {
      if (drawn.size <= KEPT) break;
      drawn.delete(old);
      void was.then((gone) => gone && URL.revokeObjectURL(gone)).catch(() => undefined);
    }
  }
  return url;
}

/** What something shows on a page that holds it. The last picture stays until the next is drawn. */
export function usePicture(artifact: Artifact | undefined): string | null {
  const [url, setUrl] = useState<string | null>(null);
  const [theme, setTheme] = useState(coverTheme);
  useEffect(() => {
    const watch = new MutationObserver(() => setTheme(coverTheme()));
    watch.observe(document.documentElement, { attributeFilter: ["data-theme"] });
    return () => watch.disconnect();
  }, []);
  const id = artifact?.id;
  const version = artifact?.current_version;
  useEffect(() => {
    if (!artifact) return;
    let live = true;
    void pictureOf(artifact).then(
      (next) => live && setUrl(next),
      () => undefined,
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, version, theme]);
  return url;
}
