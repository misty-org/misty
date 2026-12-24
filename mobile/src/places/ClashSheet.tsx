import { BottomSheet, Button, Icon, OptionRow, Text } from "@misty/ui-native";
import { CopyPlus, Replace, SkipForward } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState } from "react";
import { AccessibilityInfo, View } from "react-native";
import { answered, findClashes, keepsReplaced, settled, type Answer, type Answers, type Clash } from "./clashes";
import { addFailed, whileLooking } from "./copy_list";
import { bytesText, dateText, titleFor } from "./file_words";
import type { Going, OpenPlace, Over } from "./source";

type Asking = {
  id: number;
  clashes: Clash[];
  to: OpenPlace;
  toName: string;
  how: "copy" | "move";
  /** Given nothing when the person changed their mind. */
  done: (answers?: Answers) => void;
};

/** `here` says that the files are in the place already where they go. */
type More = { how?: "copy" | "move"; here?: boolean };
type Goes<Item> = { files: Item[]; over: Over };

let count = 0;

/**
 * Asks what to do with names that are taken, before anything is copied. `ask` answers with what still goes there, or
 * with nothing when the person closed the question. It throws when the folder can't be looked at.
 */
export function useClashes() {
  const [asking, setAsking] = useState<Asking>();
  const [open, setOpen] = useState(false);
  const now = useRef<Asking>(undefined);
  const left = useRef(false);
  useEffect(() => {
    left.current = false;
    return () => {
      left.current = true;
      now.current?.done();
    };
  }, []);
  const ask = useCallback(async <Item extends Going>(
    files: readonly Item[], to: OpenPlace, into: string, toName: string, { how = "copy", here = false }: More = {},
  ): Promise<Goes<Item> | undefined> => {
    const clashes = await whileLooking(toName, to.place.id, () => findClashes(files, to, into, here));
    // Once the page is gone there is nobody to ask, and keeping both loses nothing.
    if (!clashes.length || left.current) return { files: [...files], over: new Map() };
    const answers = await new Promise<Answers | undefined>((resolve) => {
      const done = (given?: Answers) => {
        now.current = undefined;
        setOpen(false);
        resolve(given);
      };
      now.current = { id: ++count, clashes, to, toName, how, done };
      setAsking(now.current);
      setOpen(true);
    });
    return answers && settled(files, clashes, answers);
  }, []);
  /** Asks, and then starts. A folder that can't be looked at waits with the copies. `forget` is given what doesn't go there. */
  const askThen = useCallback(async <Item extends Going>(
    files: readonly Item[], to: OpenPlace, into: string, toName: string, start: (goes: Goes<Item>) => void, forget?: (files: Item[]) => void,
  ) => {
    const act = async () => {
      try {
        const goes = await ask(files, to, into, toName);
        const kept = new Set(goes?.files.map(({ path }) => path));
        forget?.(files.filter(({ path }) => !kept.has(path)));
        if (goes) start(goes);
      } catch (error) {
        addFailed({
          label: `Couldn't copy ${titleFor(files)} to ${toName}`,
          problem: error instanceof Error ? error.message : "Something went wrong. Try again.",
          places: [to.place.id],
          again: { label: "Try again", act: () => void act() },
          forget: () => forget?.([...files]),
        });
      }
    };
    if (files.length) await act();
  }, [ask]);
  return { ask, askThen, clashSheet: asking ? <ClashSheet key={asking.id} {...asking} open={open} /> : null };
}

const about = ({ folder, size, modifiedAt }: Omit<Going, "path" | "name">) =>
  [folder ? "a folder" : size ? bytesText(size) : "", modifiedAt ? `changed ${dateText(modifiedAt)}` : ""].filter(Boolean).join(", ");

function ClashSheet({ open, clashes, to: { place, source }, toName, how, done }: Omit<Asking, "id"> & { open: boolean }) {
  const [answers, setAnswers] = useState<Answers>(new Map());
  const [all, setAll] = useState(false);
  const left = clashes.filter(({ item }) => !answers.has(item.path));
  // The last one stays in the sheet while it leaves.
  const { item, there, replaces } = left[0] ?? clashes.at(-1)!;
  const many = all && left.length > 1;
  const title = `“${there.name}” is already in ${toName}`;
  const give = (answer: Answer) => {
    const next = answered(clashes, answers, answer, many);
    setAnswers(next);
    const following = clashes.find((clash) => !next.has(clash.item.path));
    if (!following) return done(next);
    setAll(false);
    AccessibilityInfo.announceForAccessibility(`“${following.there.name}” is already in ${toName}`);
  };
  const forever = !keepsReplaced(source);
  const goes = forever
    ? many
      ? "The ones there are deleted for good."
      : there.folder
        ? "The folder there is deleted for good, with everything in it."
        : "The one there is deleted for good."
    : `The ${many ? "ones there go" : "one there goes"} to the ${place.kind === "storage" ? "trash in" : "Trash on"} ${place.name}.`;
  const stays = how === "move" ? (many ? "These stay where they are." : "This one stays where it is.") : many ? "These aren't copied." : "This one isn't copied.";
  const [old, fresh] = [about(there), about(item)];
  return (
    <BottomSheet
      open={open}
      onClose={() => done()}
      title={title}
      footer={<Button size="lg" variant="secondary" label="Cancel" onPress={() => done()} className="mx-3 mt-2" />}
    >
      <View className="gap-0.5 px-4 pb-2">
        {old ? <Text tone="muted">{`There now: ${old}`}</Text> : null}
        {fresh ? <Text tone="muted">{`The new one: ${fresh}`}</Text> : null}
      </View>
      <View className="gap-0.5">
        <OptionRow
          label="Keep both"
          line={many ? "The new ones get a number." : "The new one gets a number."}
          mark={<Icon icon={CopyPlus} color="cream-muted" />}
          onPress={() => give("both")}
        />
        <OptionRow label="Skip" line={stays} mark={<Icon icon={SkipForward} color="cream-muted" />} onPress={() => give("skip")} />
        {replaces ? (
          <OptionRow
            label={forever ? "Replace, can't be undone" : "Replace"}
            line={goes}
            danger={forever}
            mark={<Icon icon={Replace} color={forever ? "danger" : "cream-muted"} />}
            onPress={() => give("replace")}
          />
        ) : null}
        {left.length > 1 ? <OptionRow many label={`Do this for all ${left.length}`} selected={all} onPress={() => setAll(!all)} /> : null}
      </View>
    </BottomSheet>
  );
}
