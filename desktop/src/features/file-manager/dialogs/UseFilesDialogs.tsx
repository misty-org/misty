import { Fragment, useEffect, useMemo, useRef, useState } from "react";
import { RenameItemDialog, useConfirmDelete } from "@misty-ui/desktop";
import type { Conflict, Failure, Plan, PutBackDoubt, Resolution } from "@/features/file-access";
import { forgetFailedSignIn, useFailedSignIn } from "@/features/file-manager/settings/signIns";
import { ArchiveDialog } from "./ArchiveDialog";
import { ArrangeDialog, type ArrangeAsk } from "./ArrangeDialog";
import { AttributesDialog } from "./AttributesDialog";
import { SizesDialog, type SizesRoot } from "./SizesDialog";
import { BatchRenameDialog } from "./BatchRenameDialog";
import { CompareDialog } from "./CompareDialog";
import { ConflictDialog } from "./ConflictDialog";
import { DuplicatesDialog } from "./DuplicatesDialog";
import { PutBackDialog, type PutBackAnswers } from "./PutBackDialog";
import { TextCompareDialog } from "./TextCompareDialog";
import { AddLocationDialog } from "./AddLocationDialog";
import { useTrashNotice } from "./UseTrashNotice";

export type NameAsk = {
  title: string;
  initial: string;
  confirmLabel?: string;
  fieldLabel?: string;
  onConfirm(name: string): Promise<unknown>;
};

type Answers = Record<string, Resolution> | null;

type Renamed = (created: string[], failed: Failure[]) => void;

/** One that something waits for the answer to, so it is always asked and never dropped. */
type Question =
  | {
      kind: "conflicts";
      conflicts: Conflict[];
      op: "copy" | "move";
      dir: string;
      done(answers: Answers): void;
    }
  | { kind: "put-back"; doubts: PutBackDoubt[]; done(answers: PutBackAnswers | null): void };

type Shown =
  | Question
  | ({ kind: "name" } & NameAsk)
  | { kind: "batch-rename"; paths: string[]; done: Renamed }
  | { kind: "compare"; left: string; right: string; saved(): void }
  | { kind: "compare-text"; left: string; right: string; saved(): void }
  | { kind: "archive"; path: string; stamp: number; extract(items?: string[]): void }
  | { kind: "duplicates"; dir: string }
  | { kind: "arrange"; ask: ArrangeAsk }
  | { kind: "attributes"; path: string; saved(): void }
  | { kind: "sizes"; root: SizesRoot }
  | { kind: "add-location" };

/** Two of one kind are told apart by their `key`, so nothing answered in one carries over. */
type Open = Shown & { key: number };

const asks = ({ kind }: Shown) => kind === "conflicts" || kind === "put-back";

export type FilesDialogs = {
  name(ask: NameAsk): void;
  conflicts(conflicts: Conflict[], op: "copy" | "move", dir: string): Promise<Answers>;
  batchRename(paths: string[], done: Renamed): void;
  /** `saved` runs after a text file in them was changed. */
  compare(left: string, right: string, saved: () => void): void;
  compareText(left: string, right: string, saved: () => void): void;
  archive(path: string, stamp: number, extract: (items?: string[]) => void): void;
  /** What to do with items that can't simply go back; null when the person would rather not. */
  putBack(doubts: PutBackDoubt[]): Promise<PutBackAnswers | null>;
  duplicates(dir: string): void;
  arrange(ask: ArrangeAsk): void;
  attributes(path: string, saved: () => void): void;
  sizes(root: SizesRoot): void;
  addLocation(): void;
  /** Asked before anything moves to the Trash: false when the person would rather not. */
  trashReady(): Promise<boolean>;
  confirm: ReturnType<typeof useConfirmDelete>["confirm"];
};

export function FilesDialogsHost({
  onReady,
  trash,
  apply,
}: {
  onReady(dialogs: FilesDialogs | null): void;
  trash(paths: string[]): Promise<void>;
  apply(plan: Plan, title: string, dir: string): Promise<void>;
}) {
  /** The first is on screen, and the questions behind it wait their turn. */
  const [queue, setQueue] = useState<Open[]>([]);
  const open = queue.at(0);
  const { confirm, dialog } = useConfirmDelete();
  const { ready: trashReady, notice } = useTrashNotice();
  const failedSignIn = useFailedSignIn("files");
  const waiting = useRef(new Set<() => void>());
  const close = () => setQueue((now) => now.filter((each) => each !== open));

  const ask = useMemo((): FilesDialogs => {
    let keys = 0;
    const show = (next: Shown) => {
      keys += 1;
      const opened = { ...next, key: keys };
      setQueue((now) => [opened, ...now.filter(asks)]);
    };
    const question = <T,>(make: (done: (answers: T | null) => void) => Question) =>
      new Promise<T | null>((resolve) => {
        const drop = () => resolve(null);
        const asked = make((answers) => {
          waiting.current.delete(drop);
          resolve(answers);
        });
        waiting.current.add(drop);
        keys += 1;
        const opened = { ...asked, key: keys };
        setQueue((now) => [...now, opened]);
      });
    return {
      name: (named) => show({ kind: "name", ...named }),
      conflicts: (conflicts, op, dir) =>
        question<Record<string, Resolution>>((done) => ({
          kind: "conflicts",
          conflicts,
          op,
          dir,
          done,
        })),
      batchRename: (paths, done) => show({ kind: "batch-rename", paths, done }),
      compare: (left, right, saved) => show({ kind: "compare", left, right, saved }),
      compareText: (left, right, saved) => show({ kind: "compare-text", left, right, saved }),
      archive: (path, stamp, extract) => show({ kind: "archive", path, stamp, extract }),
      putBack: (doubts) => question<PutBackAnswers>((done) => ({ kind: "put-back", doubts, done })),
      duplicates: (dir) => show({ kind: "duplicates", dir }),
      arrange: (asked) => show({ kind: "arrange", ask: asked }),
      attributes: (path, saved) => show({ kind: "attributes", path, saved }),
      sizes: (root) => show({ kind: "sizes", root }),
      addLocation: () => show({ kind: "add-location" }),
      trashReady,
      confirm,
    };
  }, [confirm, trashReady]);

  useEffect(() => {
    onReady(ask);
    return () => onReady(null);
  }, [ask, onReady]);

  useEffect(() => {
    const drops = waiting.current;
    return () => {
      for (const drop of drops) drop();
      drops.clear();
    };
  }, []);

  const trashAsked = async (paths: string[]) => {
    if (!(await trashReady())) return false;
    await trash(paths);
    return true;
  };
  const applyAsked = async (plan: Plan, title: string, dir: string) => {
    const trashes = plan.trashAfter.length > 0 || plan.moves.some((move) => move.replace);
    if (trashes && !(await trashReady())) return false;
    await apply(plan, title, dir);
    return true;
  };

  let node = null;
  if (open?.kind === "name")
    node = (
      <RenameItemDialog
        title={open.title}
        initialName={open.initial}
        confirmLabel={open.confirmLabel}
        fieldLabel={open.fieldLabel}
        onConfirm={open.onConfirm}
        onClose={close}
      />
    );
  else if (open?.kind === "conflicts")
    node = (
      <ConflictDialog
        conflicts={open.conflicts}
        op={open.op}
        dir={open.dir}
        onDone={(answers) => {
          close();
          open.done(answers);
        }}
      />
    );
  else if (open?.kind === "batch-rename")
    node = (
      <BatchRenameDialog
        paths={open.paths}
        onClose={close}
        onDone={(created, failed) => {
          close();
          open.done(created, failed);
        }}
      />
    );
  else if (open?.kind === "compare")
    node = (
      <CompareDialog left={open.left} right={open.right} onSaved={open.saved} onClose={close} />
    );
  else if (open?.kind === "compare-text")
    node = (
      <TextCompareDialog left={open.left} right={open.right} onSaved={open.saved} onClose={close} />
    );
  else if (open?.kind === "archive")
    node = (
      <ArchiveDialog path={open.path} stamp={open.stamp} onExtract={open.extract} onClose={close} />
    );
  else if (open?.kind === "put-back")
    node = (
      <PutBackDialog
        doubts={open.doubts}
        onDone={(answers) => {
          close();
          open.done(answers);
        }}
      />
    );
  else if (open?.kind === "duplicates")
    node = <DuplicatesDialog dir={open.dir} onTrash={trashAsked} onClose={close} />;
  else if (open?.kind === "arrange")
    node = <ArrangeDialog ask={open.ask} onApply={applyAsked} onClose={close} />;
  else if (open?.kind === "attributes")
    node = <AttributesDialog path={open.path} onSaved={open.saved} onClose={close} />;
  else if (open?.kind === "sizes") node = <SizesDialog root={open.root} onClose={close} />;
  else if (open?.kind === "add-location") node = <AddLocationDialog onClose={close} />;
  else if (failedSignIn)
    node = <AddLocationDialog key="failed" failed={failedSignIn} onClose={forgetFailedSignIn} />;

  return (
    <>
      <Fragment key={open?.key}>{node}</Fragment>
      {dialog}
      {notice}
    </>
  );
}
