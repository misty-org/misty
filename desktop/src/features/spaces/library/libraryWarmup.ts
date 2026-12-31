import { artifactsAPI } from "@/features/spaces/api/artifacts";
import { fetchArtifactBytesCached } from "@/features/spaces/artifacts/artifactHandoff";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { isOfficeDoc } from "@/features/spaces/docs/docsRoute";
import { preloadSpaceSection } from "@/features/spaces/overview/SpaceSectionView";
import { blankOfficeFilesPort } from "@/features/spaces/overview/sectionPorts";
import { roomOf, type RoomKind } from "@/features/spaces/rooms/roomKinds";

const isOfficeSheet = (artifact: Artifact) => /\.xlsx$/i.test(artifact.name);
const isOfficeSlidesArtifact = (name: string) => /\.pptx$/i.test(name);

const PREFETCH_MAX_BYTES = 20 * 1024 * 1024;

const warmedKinds = new Map<RoomKind, Promise<void>>();
let scheduledAll = false;

let blankDocxPromise: Promise<Uint8Array> | null = null;
let blankXlsxPromise: Promise<Uint8Array> | null = null;
let blankPptxPromise: Promise<Uint8Array> | null = null;

function cachedBlank(
  current: Promise<Uint8Array> | null,
  assign: (next: Promise<Uint8Array> | null) => void,
  make: () => Promise<Uint8Array>,
): Promise<Uint8Array> {
  if (current) return current;
  const promise = make().catch((error) => {
    assign(null);
    throw error;
  });
  assign(promise);
  return promise;
}

/** Cached blank `.docx` bytes — generated once per app session instead of on every New click. */
export function getBlankDocxBytes(): Promise<Uint8Array> {
  return cachedBlank(
    blankDocxPromise,
    (next) => {
      blankDocxPromise = next;
    },
    () => blankOfficeFilesPort.maybe()?.createBlankDocxBytes() ?? Promise.resolve(new Uint8Array()),
  );
}

/** Cached blank `.xlsx` bytes — generated once per app session. */
export function getBlankXlsxBytes(): Promise<Uint8Array> {
  return cachedBlank(
    blankXlsxPromise,
    (next) => {
      blankXlsxPromise = next;
    },
    () => blankOfficeFilesPort.maybe()?.createBlankXlsxBytes() ?? Promise.resolve(new Uint8Array()),
  );
}

/** Cached blank `.pptx` bytes — generated once per app session. */
export function getBlankPptxBytes(): Promise<Uint8Array> {
  return cachedBlank(
    blankPptxPromise,
    (next) => {
      blankPptxPromise = next;
    },
    () => blankOfficeFilesPort.maybe()?.createBlankPptxBytes() ?? Promise.resolve(new Uint8Array()),
  );
}

/** Preloads a Library app's route chunk, editor bundle, and WASM engine (deduplicated). */
export function warmLibraryKind(kind: RoomKind): Promise<void> {
  const existing = warmedKinds.get(kind);
  if (existing) return existing;

  const task = (async () => {
    const route = preloadSpaceSection(kind).catch(() => undefined);
    if (kind === "docs") {
      await Promise.all([
        route,
        import("@misty-ui/desktop/docs").then((mod) => mod.warmDocsEngine()).catch(() => undefined),
      ]);
    } else if (kind === "sheets") {
      await Promise.all([
        route,
        import("@misty-ui/desktop/sheets")
          .then((mod) => mod.warmSheetsEngine())
          .catch(() => undefined),
      ]);
    } else if (kind === "slides") {
      await Promise.all([
        route,
        import("@misty-ui/desktop/slides")
          .then((mod) => {
            mod.warmSlidesEngine();
          })
          .catch(() => undefined),
      ]);
    } else {
      await route;
    }
  })();

  warmedKinds.set(kind, task);
  return task;
}

function runIdle(fn: () => void, timeoutMs: number): void {
  const win = typeof window !== "undefined" ? window : null;
  if (win && "requestIdleCallback" in win) {
    (
      win as Window & {
        requestIdleCallback: (cb: () => void, opts?: { timeout: number }) => number;
      }
    ).requestIdleCallback(fn, { timeout: timeoutMs });
  } else {
    setTimeout(fn, Math.min(timeoutMs, 150));
  }
}

/**
 * Staggers background warming of every Library editor when the user enters Library,
 * starting with the lightest / off-thread engines so the Library list stays 60fps.
 */
export function warmLibraryAll(): void {
  if (scheduledAll) return;
  scheduledAll = true;
  void preloadSpaceSection("artifacts").catch(() => undefined);
  // Stagger: Sheets (7.4 MB) & Slides (17 MB in Worker) first, then Docs (39 MB streaming),
  // then Page & Whiteboard chunks.
  const order: readonly RoomKind[] = ["sheets", "slides", "docs", "page", "whiteboard"];
  let index = 0;
  const next = () => {
    if (index >= order.length) return;
    const kind = order[index++];
    void warmLibraryKind(kind).finally(() => {
      if (index < order.length) {
        setTimeout(() => runIdle(next, 1200), 120);
      }
    });
  };
  runIdle(next, 400);
}

/** Warms the editor and prefetches decrypted bytes when hovering/focusing a Library item. */
export function prefetchLibraryArtifact(artifact: Artifact): void {
  const kind = roomOf(artifact);
  if (kind) void warmLibraryKind(kind);

  const isOffice =
    isOfficeDoc(artifact) || isOfficeSheet(artifact) || isOfficeSlidesArtifact(artifact.name);
  if (!isOffice || artifact.size > PREFETCH_MAX_BYTES) return;

  void fetchArtifactBytesCached(artifact.space_id, artifact.id, () =>
    artifactsAPI.bytes(artifact.space_id, artifact.id),
  ).catch(() => undefined);
}
