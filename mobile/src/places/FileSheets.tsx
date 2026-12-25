import { ActionSheet, afterSheet, BottomSheet, Button, ConfirmSheet, ProgressRow, Text, TextField, type ActionRow } from "@misty/ui-native";
import { File } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { ArrowDownToLine, Copy, CopyPlus, Eye, FolderInput, GalleryVerticalEnd, Info, PencilLine, Pin, PinOff, Share, Star, StarOff, Tag, Trash2, Wrench } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { phoneWord } from "@/shell/this_phone";
import { AlbumSheet } from "./AlbumSheet";
import { DetailsSheet } from "./DetailsSheet";
import { farText, nameProblem, titleFor } from "./file_words";
import { useFiles } from "./files_store";
import { fitsAlbum, followKept, isStarred, star, useKept } from "./kept_items";
import { mistyFolder } from "./phone";
import { followPins, usePin } from "./pins";
import { sharedFile } from "./phone_cache";
import { removeAsked, removeFiles } from "./removing";
import { isFar, wasStopped, type OpenPlace, type PhoneFile, type Progress } from "./source";
import { TagSheet } from "./TagSheet";
import { ToolSheet, toolsFor, type ToolAct } from "./ToolSheet";

export type FilesAct = "open" | "save" | "share" | "rename" | "copy" | "move" | "duplicate" | "tags" | "album" | "tools" | "details" | "remove";
/** Pinning and starring happen in the menu itself, so nobody else has to act on them. */
type MenuAct = FilesAct | "pin" | "star";
export type FarAct = Extract<FilesAct, "open" | "save" | "copy" | "move" | "duplicate"> | ToolAct;
export type FilesStep = "menu" | Extract<FilesAct, "share" | "rename" | "tags" | "album" | "tools" | "details" | "remove">;

const steps: ReadonlySet<string> = new Set<FilesStep>(["menu", "share", "rename", "tags", "album", "tools", "details", "remove"]);
/** Whether it goes on in a sheet, and not on a page of its own. */
export const isStep = (act: string): act is FilesStep => steps.has(act);

/** What can be done with these files where they are. */
export function actsFor(at: OpenPlace, files: readonly PhoneFile[]): ReadonlySet<MenuAct> {
  const { place, source } = at;
  // A shelf in Photos is only a way to look at the photos in it.
  const shelves = place.kind === "photos" && files.some((file) => file.folder);
  const acts = new Set<MenuAct>(["copy", "star"]);
  const own = files.every((file) => !file.readOnly);
  const [only, more] = files;
  if (only && !more) {
    acts.add("open").add("details");
    if (!only.folder) acts.add("share");
    if (own && source.rename) acts.add("rename");
    if (only.folder && isFar(place)) acts.add("pin");
  }
  // Another computer shows the tags its own files have, and they are changed there.
  if (place.kind !== "computer" && !shelves) acts.add("tags");
  if (files.every(fitsAlbum)) acts.add("album");
  if (place.kind !== "misty" && mistyFolder()) acts.add("save");
  if (own && (source.put || source.remove)) acts.add("move");
  if (source.duplicate || source.far) acts.add("duplicate");
  if (toolsFor(at, files).size) acts.add("tools");
  if (own && source.remove) acts.add("remove");
  return acts;
}

/** Pinned folders are listed in Work, under Folders. */
export const pinWord = (pinned: boolean) => (pinned ? "Unpin from Work" : "Pin to Work");

export const removeWord = ({ source }: OpenPlace) => (source.removes === "trash" ? "Move to Trash" : "Delete");

function removal({ place, source }: OpenPlace, files: readonly PhoneFile[]) {
  const what = titleFor(files);
  const it = files.length === 1 ? "It" : "They";
  if (source.removes === "trash" && place.kind === "storage")
    return { title: `Move ${what} to the trash?`, body: `${it} ${files.length === 1 ? "goes" : "go"} to the trash of ${place.name}. You can bring ${files.length === 1 ? "it" : "them"} back from there.` };
  if (source.removes === "trash")
    return {
      title: `Move ${what} to the Trash?`,
      body: `${it} ${files.length === 1 ? "goes" : "go"} to the Trash on ${place.name}. You can put ${files.length === 1 ? "it" : "them"} back.`,
    };
  return { title: `Delete ${what}?`, body: `${files.length === 1 ? "It is" : "They are"} deleted from ${place.name} for good. You can't undo this.` };
}

/** The menu of one or several files, and the step that was picked in it. */
export function FileSheets({
  at,
  files,
  step,
  onStep,
  onAct,
  onRenamed,
  onRemoved,
  onPage,
}: {
  at: OpenPlace;
  files: readonly PhoneFile[];
  step?: FilesStep;
  onStep: (step?: FilesStep) => void;
  /** What goes on outside the sheets. */
  onAct: (act: FarAct) => void;
  onRenamed?: (file: PhoneFile) => void;
  onRemoved?: () => void;
  /** This is the file's own page, so it is open already. */
  onPage?: boolean;
}) {
  const [file] = files;
  const { pinned, toggle } = usePin(at.place.id, file ?? { path: "", name: "" });
  const starred = useKept((state) => files.length > 0 && files.every(({ path }) => isStarred(state, at.place.id, path)));
  if (!file) return null;
  const { source, place } = at;
  const can = actsFor(at, files);
  const close = () => onStep(undefined);
  // iOS won't raise a sheet or a page while another sheet is leaving.
  const next = (to: FilesStep) => () => afterSheet(() => onStep(to));
  const act = (name: FarAct) => () => afterSheet(() => onAct(name));
  const remove = source.phoneAsks ? () => afterSheet(() => removeAsked(at, files, onRemoved)) : next("remove");
  const rows: (ActionRow & { act: MenuAct })[] = [
    { act: "open", label: "Open", icon: Eye, onPress: act("open") },
    { act: "save", label: `Save to this ${phoneWord}`, icon: ArrowDownToLine, onPress: act("save") },
    { act: "share", label: "Share", icon: Share, onPress: next("share") },
    { act: "rename", label: "Rename", icon: PencilLine, onPress: next("rename") },
    { act: "copy", label: "Copy to", icon: Copy, onPress: act("copy") },
    { act: "move", label: "Move to", icon: FolderInput, onPress: act("move") },
    { act: "duplicate", label: "Duplicate", icon: CopyPlus, onPress: act("duplicate") },
    { act: "star", label: starred ? "Remove star" : "Add star", icon: starred ? StarOff : Star, onPress: () => star(place.id, files, !starred) },
    { act: "tags", label: "Tags", icon: Tag, onPress: next("tags") },
    { act: "album", label: "Add to album", icon: GalleryVerticalEnd, onPress: next("album") },
    { act: "pin", label: pinWord(pinned), icon: pinned ? PinOff : Pin, onPress: toggle },
    { act: "details", label: "Details", icon: Info, onPress: next("details") },
    { act: "tools", label: "Tools", icon: Wrench, onPress: next("tools") },
    { act: "remove", label: removeWord(at), icon: Trash2, danger: true, onPress: remove },
  ];
  const question = removal(at, files);
  return (
    <>
      <ActionSheet open={step === "menu"} onClose={close} label={titleFor(files)} rows={rows.filter((row) => can.has(row.act) && !(onPage && row.act === "open"))} />
      <NameSheet
        key={`${file.path}-${step === "rename"}`}
        open={step === "rename"}
        onClose={close}
        title="Rename"
        confirm="Rename"
        name={file.name}
        folder={file.folder}
        onName={async (name) => {
          const renamed = await source.rename?.(file, name);
          useFiles.getState().changed(place.id);
          if (!renamed) return;
          followPins(place.id, file, renamed);
          followKept(place.id, file, renamed);
          onRenamed?.(renamed);
        }}
      />
      <DetailsSheet open={step === "details"} onClose={close} at={at} file={file} />
      <TagSheet open={step === "tags"} onClose={close} placeId={place.id} files={files} />
      <AlbumSheet open={step === "album"} onClose={close} placeId={place.id} files={files} />
      <ToolSheet open={step === "tools"} onClose={close} at={at} files={files} onAct={(tool) => afterSheet(() => onAct(tool))} />
      <ConfirmSheet
        open={step === "remove"}
        onClose={close}
        {...question}
        confirm={removeWord(at)}
        danger
        onConfirm={async () => {
          if (await removeFiles(at, files)) onRemoved?.();
        }}
      />
      {step === "share" ? <ShareSheet at={at} file={file} onClose={close} /> : null}
    </>
  );
}

const endingOf = (name: string) => /.(\.[^.\s]+)$/.exec(name)?.[1] ?? "";

/** Asks for a name, and says what is wrong with it before it is used. */
export function NameSheet({
  open,
  onClose,
  title,
  confirm,
  name,
  folder,
  onName,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  confirm: string;
  name: string;
  folder: boolean;
  onName: (name: string) => Promise<unknown>;
}) {
  const [words, setWords] = useState(name);
  const [touched, setTouched] = useState(false);
  const ending = folder ? "" : endingOf(name);
  const problem = nameProblem(words);
  const lost = ending && !problem && endingOf(words) !== ending;
  return (
    <ConfirmSheet open={open} onClose={onClose} title={title} confirm={confirm} disabled={Boolean(problem)} onConfirm={() => onName(words.trim())}>
      {(submit) => (
        <>
          <TextField
            autoFocus
            label="Name"
            value={words}
            autoCorrect={false}
            // The ending stays unless the person means to change it.
            selection={touched ? undefined : { start: 0, end: name.length - ending.length }}
            onChangeText={(next) => {
              setTouched(true);
              setWords(next);
            }}
            onSubmitEditing={submit}
          />
          {words && problem ? <Text size="meta" tone="danger" className="px-1">{problem}</Text> : null}
          {lost ? <Text size="meta" tone="muted" className="px-1">{`Without “${ending}” at the end, it may open in another app or in none.`}</Text> : null}
        </>
      )}
    </ConfirmSheet>
  );
}

/** Brings a file to this phone if it isn't here, then hands it to another app under its own name. */
function ShareSheet({ at: { source }, file, onClose }: { at: OpenPlace; file: PhoneFile; onClose: () => void }) {
  const [far, setFar] = useState({ done: 0, total: file.size });
  const [problem, setProblem] = useState<string>();
  const [open, setOpen] = useState(false);
  const turn = useRef<AbortController>(undefined);
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    const now = new AbortController();
    turn.current = now;
    // Most files are here at once, and then there is nothing to show.
    const timer = setTimeout(() => setOpen(true), 400);
    const progress: Progress = (done, total) => setFar({ done, total });
    void (async () => {
      try {
        const { uri } = await source.contents(file, progress, now.signal);
        if (now.signal.aborted) return;
        const copy = sharedFile(file.name);
        await new File(uri).copy(copy);
        clearTimeout(timer);
        setOpen(false);
        afterSheet(async () => {
          await Sharing.shareAsync(copy.uri).catch(() => undefined);
          close.current();
        });
      } catch (error) {
        clearTimeout(timer);
        if (now.signal.aborted) return;
        if (wasStopped(error)) return close.current();
        setProblem(error instanceof Error ? error.message : "It couldn't be shared. Try again.");
        setOpen(true);
      }
    })();
    return () => {
      clearTimeout(timer);
      now.abort();
    };
  }, [file, source]);
  const stop = () => {
    turn.current?.abort();
    setOpen(false);
    afterSheet(() => close.current());
  };
  return (
    <BottomSheet
      open={open}
      onClose={stop}
      title="Share"
      footer={<Button size="lg" variant="secondary" label={problem ? "Close" : "Stop"} onPress={stop} className="mx-3 mt-2" />}
    >
      <ProgressRow
        label={problem ? `Couldn't share “${file.name}”` : `Getting “${file.name}”`}
        line={problem ?? farText(file, far)}
        part={problem || !far.total ? undefined : far.done / far.total}
        failed={Boolean(problem)}
      />
    </BottomSheet>
  );
}
