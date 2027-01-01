import { useEffect } from "react";
import { create } from "zustand";
import { disk, fileEvents, onFilesEvent, type JobRow, type Source } from "@features/files/access";

const LISTING = "sources.list";
const NAMED = 3;

export type LeftOutReason = "closed" | "same-name";

/** A folder that is there but couldn't be listed. */
export interface LeftOut {
  path: string;
  why: LeftOutReason;
}

type Listed = Pick<JobRow, "kind" | "status" | "output">;

/** The folders each place's newest listing left out, by the place's id. */
export const useLeftOutStore = create<{ bySource: Record<string, LeftOut[]> }>(() => ({
  bySource: {},
}));

function isLeftOut(value: unknown): value is LeftOut {
  const { path, why } = (value ?? {}) as Partial<LeftOut>;
  return typeof path === "string" && (why === "closed" || why === "same-name");
}

function saidBy({ kind, status, output }: Listed): { source: string; folders: LeftOut[] } | null {
  if (kind !== LISTING || status !== "completed") return null;
  const { source, leftOut } = (output ?? {}) as { source?: unknown; leftOut?: unknown };
  if (typeof source !== "string" || !Array.isArray(leftOut)) return null;
  return { source, folders: leftOut.filter(isLeftOut) };
}

/** `rows` come newest first. */
function keep(rows: Listed[]) {
  const found: Record<string, LeftOut[]> = {};
  for (const row of rows) {
    const said = saidBy(row);
    if (said) found[said.source] ??= said.folders;
  }
  useLeftOutStore.setState(({ bySource }) => ({ bySource: { ...bySource, ...found } }));
}

let following = false;

export function useLoadLeftOut() {
  useEffect(() => {
    void disk.jobs().then(
      (rows) => keep(rows ?? []),
      () => undefined,
    );
    if (following) return;
    following = true;
    onFilesEvent<Listed>(fileEvents.job, (job) => keep([job]));
  }, []);
}

const nothing: LeftOut[] = [];

export const useLeftOut = (source: Source): LeftOut[] =>
  useLeftOutStore((state) => state.bySource[source.id]) ?? nothing;

export const whyLeftOut: Record<LeftOutReason, string> = {
  closed: "This account can't open it",
  "same-name": "Two items there share a name",
};

const fixes: Record<LeftOutReason, string> = {
  closed: "Check that this account can open them",
  "same-name": "Rename one of the items that share a name",
};

/** What to do about the folders left out, for the reasons that apply. */
export function leftOutFix(folders: LeftOut[]): string {
  const reasons = (["closed", "same-name"] as const).filter((why) =>
    folders.some((folder) => folder.why === why),
  );
  return reasons.map((why) => `${fixes[why]}.`).join(" ");
}

export function leftOutLine(folders: LeftOut[]): string | undefined {
  if (!folders.length) return undefined;
  const more = folders.length - NAMED;
  const names = folders
    .slice(0, NAMED)
    .map(({ path }) => path)
    .join(", ");
  return `Not listed: ${names}${more > 0 ? ` and ${more} more` : ""}. ${leftOutFix(folders)}`;
}
