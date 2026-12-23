import { useThemeColor } from "@misty/ui-native";
import { useNavigation, usePreventRemove, type NavigationAction } from "@react-navigation/native";
import type { NativeStackNavigationProp } from "@react-navigation/native-stack";
import { File } from "expo-file-system";
import { useEffect, useRef, useState } from "react";
import { AppState, Linking, useColorScheme } from "react-native";
import { me, useChats } from "@/model/chat_store";
import { latest, useLibrary } from "@/model/library_store";
import type { LibraryFile } from "@/model/library_types";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/shell/PackedPage";
import type { Pages } from "@/shell/pages";
import page from "../../assets/boards/boards.html";
import type { Opening, Told } from "../../../packages/boards/src/bridge";
import { contentsOf, keptFile } from "./contents";
import { useEditFrame } from "./edit/frame";
import type { Keeper } from "./edit/keeper";
import { kindOf, renamed, titleOf } from "./kinds";

const opens = /^(https?|mailto|tel):/i;
const types: Record<string, string> = {
  png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", heic: "image/heic", svg: "image/svg+xml",
  mp4: "video/mp4", mov: "video/quicktime", mp3: "audio/mpeg", m4a: "audio/mp4", wav: "audio/wav", pdf: "application/pdf",
};
/** How long leaving waits for a page that doesn't answer. */
const patience = 1500;
/** The largest file a board shows from the Library. A page holds it in memory whole. */
const largest = 20_000_000;

/** A canvas or a whiteboard, in the desktop's own editor on a page packed into the app. The page has no network and no other files. */
export function BoardViewer({ file, uri, kind, keep, onProblem }: { file: LibraryFile; uri: string; kind: Opening["kind"]; keep?: Keeper; onProblem: (error: unknown) => void }) {
  const navigation = useNavigation<NativeStackNavigationProp<Pages>>();
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  const accent = useThemeColor("tone-blue");
  const web = useRef<PackedPageHandle>(null);
  const [read, setRead] = useState(false);
  const [shown, setShown] = useState(false);
  const [editing, setEditing] = useState(false);
  const [history, setHistory] = useState({ canUndo: false, canRedo: false });
  /** The page has a change that it hasn't sent yet. */
  const [unsent, setUnsent] = useState(false);
  /** What Done or going back still has to do, once the page has sent everything. */
  const after = useRef<() => void>(undefined);
  /** The newest contents, for opening again if iOS ends the page to save memory. */
  const contents = useRef<string>(undefined);

  useEffect(() => {
    let wanted = true;
    new File(uri)
      .text()
      .then((text) => {
        if (!wanted) return;
        contents.current = text;
        setRead(true);
      })
      .catch((error: unknown) => wanted && onProblem(error));
    return () => {
      wanted = false;
    };
    // It opens once. What is saved later comes from the page itself.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uri]);

  const run = (what: keyof Window["misty"], ...values: unknown[]) => web.current?.run(what, ...values);
  const answered = () => {
    const next = after.current;
    after.current = undefined;
    next?.();
  };
  /** Has the page send what is left, and then goes on. */
  const finish = (next: () => void) => {
    after.current = next;
    run("done");
    setTimeout(() => after.current === next && answered(), patience);
  };
  usePreventRemove(unsent, ({ data }: { data: { action: NavigationAction } }) =>
    finish(() => {
      setUnsent(false);
      navigation.dispatch(data.action);
    }),
  );
  useEffect(() => {
    if (shown) run("look", dark, colors);
  }, [colors, dark, shown]);
  useEditFrame(Boolean(keep && editing && kind === "canvas"), {
    ...history,
    undo: () => run("undo"),
    redo: () => run("redo"),
    done: () =>
      finish(() => {
        setEditing(false);
        void keep?.flush();
      }),
  });

  const open = () => {
    const people = useChats.getState().people.filter((person) => !person.ownerId).map(({ id, name }) => ({ id, name, color: accent }));
    const opening: Opening = {
      kind,
      text: contents.current ?? "",
      id: file.id,
      name: titleOf(file.name),
      editable: Boolean(keep),
      dark,
      colors,
      me: people.find((person) => person.id === me) ?? { id: me, name: "You", color: accent },
      people,
      canvases: useLibrary
        .getState()
        .files.filter((item) => item.spaceId === file.spaceId && item.id !== file.id && kindOf(item.name) === "canvas")
        .map((item) => ({ id: item.id, name: titleOf(item.name), at: new Date(latest(item).at).toISOString() })),
    };
    run("open", opening);
  };
  /** Adds what is dropped into a board to the same Library, so it has versions and an owner like any file. */
  const keepFile = async (name: string, data: string) => {
    const to = keptFile(name);
    await to.write(data, { encoding: "base64" });
    return { id: useLibrary.getState().add(file.spaceId, name, to.uri, to.size), name };
  };
  const readFile = async (id: string) => {
    // A board shows only what is in its own Space.
    const found = useLibrary.getState().files.find((item) => item.id === id && item.spaceId === file.spaceId);
    const version = found && latest(found);
    if (!found || !version || version.size > largest) return null;
    const type = types[/\.([^.]+)$/.exec(found.name)?.[1]?.toLowerCase() ?? ""] ?? "application/octet-stream";
    return `data:${type};base64,${await new File(await contentsOf(version)).base64()}`;
  };
  const hear = (told: Told) => {
    switch (told.type) {
      case "ready":
        return open();
      case "opened":
        return setShown(true);
      case "failed":
        return onProblem(new Error(told.problem));
      case "unsent":
        return setUnsent(told.on);
      case "changed":
        contents.current = told.text;
        setEditing(true);
        setUnsent(false);
        keep?.changed(async (to) => {
          const kept = new File(to);
          await kept.write(told.text);
          return kept.size;
        });
        // There is no later for an app that is being left.
        return void (AppState.currentState !== "active" && keep?.flush());
      case "done":
        return answered();
      case "title":
        return keep && told.title !== titleOf(file.name) ? useLibrary.getState().rename(file.id, renamed(file.name, told.title.replace(/[/\\:]/g, "-"))) : undefined;
      case "history":
        return setHistory({ canUndo: told.canUndo, canRedo: told.canRedo });
      case "writing":
        return void (told.on && setEditing(true));
      case "link":
        return void (opens.test(told.url) && Linking.openURL(told.url));
      case "file":
        return useLibrary.getState().files.some((item) => item.id === told.id && item.spaceId === file.spaceId) ? navigation.push("File", { id: told.id }) : undefined;
      case "keep":
        return void keepFile(told.name, told.data).catch(() => null).then((saved) => run("answer", told.ask, saved));
      case "asset":
        return void readFile(told.id).catch(() => null).then((data) => run("answer", told.ask, data));
    }
  };

  return (
    <PackedPage
      ref={web}
      page={read ? page : undefined}
      shown={shown}
      onHear={hear}
      onEnded={() => {
        setShown(false);
        setUnsent(false);
      }}
      onProblem={onProblem}
    />
  );
}
