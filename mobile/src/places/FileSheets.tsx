import { ActionSheet, afterSheet, BottomSheet, Button, ConfirmSheet, GroupRow, ProgressRow, RowGroup, Text, TextField, type ActionRow } from "@misty/ui-native";
import { File } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { ArrowDownToLine, Copy, CopyPlus, Eye, FolderInput, Info, PencilLine, Pin, PinOff, Share, Trash2 } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { isComputer } from "./computer_source";
import type { OpenPlace } from "./copies";
import { bytesText, countText, dateText, farText, folderAbove, kindWord, nameProblem, titleFor } from "./file_words";
import { useFiles } from "./files_store";
import { mistyFolder } from "./phone";
import { followPins, usePin } from "./pins";
import { sharedFile } from "./phone_cache";
import { removeAsked, removeFiles } from "./removing";
import { wasStopped, type PhoneFile, type Progress } from "./source";

export type FilesAct = "open" | "save" | "share" | "rename" | "copy" | "move" | "duplicate" | "details" | "remove";
/** Pinning happens in the menu itself, so nobody else has to act on it. */
type MenuAct = FilesAct | "pin";
export type FarAct = Extract<FilesAct, "open" | "save" | "copy" | "move" | "duplicate">;
export type FilesStep = "menu" | Extract<FilesAct, "share" | "rename" | "details" | "remove">;

/** What can be done with these files where they are. */
export function actsFor({ place, source }: OpenPlace, files: readonly PhoneFile[]): ReadonlySet<MenuAct> {
  const acts = new Set<MenuAct>(["copy"]);
  const own = files.every((file) => !file.readOnly);
  const [only, more] = files;
  if (only && !more) {
    acts.add("open").add("details");
    if (!only.folder) acts.add("share");
    if (own && source.rename) acts.add("rename");
    if (only.folder && place.kind === "computer") acts.add("pin");
  }
  if (place.kind !== "misty" && mistyFolder()) acts.add("save");
  if (own && (source.put || source.remove)) acts.add("move");
  if (source.duplicate) acts.add("duplicate");
  if (own && source.remove) acts.add("remove");
  return acts;
}

/** Pinned folders are listed in Work, under Folders. */
export const pinWord = (pinned: boolean) => (pinned ? "Unpin from Work" : "Pin to Work");

export const removeWord = ({ source }: OpenPlace) => (source.removes === "trash" ? "Move to Trash" : "Delete");

function removal({ place, source }: OpenPlace, files: readonly PhoneFile[]) {
  const what = titleFor(files);
  const it = files.length === 1 ? "It" : "They";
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
}: {
  at: OpenPlace;
  files: readonly PhoneFile[];
  step?: FilesStep;
  onStep: (step?: FilesStep) => void;
  /** What goes on outside the sheets. */
  onAct: (act: FarAct) => void;
  onRenamed?: (file: PhoneFile) => void;
  onRemoved?: () => void;
}) {
  const [file] = files;
  const { pinned, toggle } = usePin(at.place.id, file ?? { path: "", name: "" });
  if (!file) return null;
  const { source, place } = at;
  const can = actsFor(at, files);
  const close = () => onStep(undefined);
  // iOS won't raise a sheet or a page while another sheet is leaving.
  const next = (to: FilesStep) => () => afterSheet(() => onStep(to));
  const act = (name: FarAct) => () => afterSheet(() => onAct(name));
  const remove = source.iosAsks ? () => afterSheet(() => removeAsked(at, files, onRemoved)) : next("remove");
  const rows: (ActionRow & { act: MenuAct })[] = [
    { act: "open", label: "Open", icon: Eye, onPress: act("open") },
    { act: "save", label: "Save to this phone", icon: ArrowDownToLine, onPress: act("save") },
    { act: "share", label: "Share", icon: Share, onPress: next("share") },
    { act: "rename", label: "Rename", icon: PencilLine, onPress: next("rename") },
    { act: "copy", label: "Copy to", icon: Copy, onPress: act("copy") },
    { act: "move", label: "Move to", icon: FolderInput, onPress: act("move") },
    { act: "duplicate", label: "Duplicate", icon: CopyPlus, onPress: act("duplicate") },
    { act: "pin", label: pinWord(pinned), icon: pinned ? PinOff : Pin, onPress: toggle },
    { act: "details", label: "Details", icon: Info, onPress: next("details") },
    { act: "remove", label: removeWord(at), icon: Trash2, danger: true, onPress: remove },
  ];
  const question = removal(at, files);
  return (
    <>
      <ActionSheet open={step === "menu"} onClose={close} label={titleFor(files)} rows={rows.filter((row) => can.has(row.act))} />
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
          onRenamed?.(renamed);
        }}
      />
      <DetailsSheet open={step === "details"} onClose={close} at={at} file={file} />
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
      />
      {words && problem ? <Text size="meta" tone="danger" className="px-1">{problem}</Text> : null}
      {lost ? <Text size="meta" tone="muted" className="px-1">{`Without “${ending}” at the end, it may open in another app or in none.`}</Text> : null}
    </ConfirmSheet>
  );
}

function DetailsSheet({ open, onClose, at: { place, source }, file }: { open: boolean; onClose: () => void; at: OpenPlace; file: PhoneFile }) {
  const [held, setHeld] = useState<{ path: string; text: string }>();
  useEffect(() => {
    if (!open || !file.folder || !isComputer(source)) return;
    let wanted = true;
    source
      .folderSize(file.path)
      .then(({ bytes, items }) => `${bytesText(bytes)}, ${countText(items)}`)
      .catch(() => "Not known")
      .then((text) => wanted && setHeld({ path: file.path, text }));
    return () => {
      wanted = false;
    };
  }, [file, open, source]);
  const counted = held?.path === file.path ? held.text : undefined;
  const size = file.folder ? counted : bytesText(file.size);
  // Photos doesn't say how large a picture is, and a folder on this phone isn't counted.
  const sized = file.folder ? isComputer(source) : place.kind !== "photos";
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={file.name}
      footer={<Button size="lg" variant="secondary" label="Close" onPress={onClose} className="mx-3 mt-3" />}
    >
      <RowGroup>
        <GroupRow label="Kind" value={kindWord(file)} />
        {sized ? <GroupRow label="Size" value={size} busy={size === undefined} /> : null}
        <GroupRow label="Last changed" value={dateText(file.modifiedAt)} />
        <GroupRow label="In" value={place.name} line={place.kind === "computer" ? folderAbove(file.path) : undefined} />
        {file.tags?.length ? <GroupRow label="Tags" value={file.tags.map((tag) => tag.name).join(", ")} /> : null}
        {file.readOnly ? <GroupRow label="Changes" value="It can only be read here" /> : null}
      </RowGroup>
    </BottomSheet>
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
