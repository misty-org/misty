import { KeyboardPage, useThemeColor } from "@misty/ui-native";
import { useNavigation, usePreventRemove, type NavigationAction } from "@react-navigation/native";
import { File } from "expo-file-system";
import { Fragment, useEffect, useRef, useState } from "react";
import { AppState, Linking, Platform, useColorScheme } from "react-native";
import { me, useChats } from "@/model/chat_store";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/shell/PackedPage";
import page from "../../assets/boards/boards.html";
import type { Opening, Told } from "../../../packages/boards/src/bridge";
import { useEditFrame } from "./edit/frame";
import type { Keeper } from "./edit/keeper";

/** What a board is called, and what it reaches where it is kept. What isn't given isn't there. */
export type BoardPlace = {
  id: string;
  title: string;
  /** The other canvases it can link to. */
  canvases: () => Opening["canvases"];
  rename?: (title: string) => void;
  /** Opens a file it links to. */
  open?: (id: string) => void;
  /** Keeps a file that was dropped into it, from base64. */
  keep?: (name: string, data: string) => Promise<{ id: string; name: string }>;
  /** A file it shows, as a data address. */
  read?: (id: string) => Promise<string | null>;
};

const opens = /^(https?|mailto|tel):/i;
/** How long leaving waits for a page that doesn't answer. */
const patience = 1500;
/** A web page on iOS makes room for the keyboard itself. This goes around the whole page, because it measures from what holds it. */
const Room = Platform.OS === "ios" ? Fragment : KeyboardPage;

/** A canvas or a whiteboard, in the desktop's own editor on a page packed into the app. The page has no network and no other files. */
export function BoardViewer({ board, uri, kind, keep, onProblem }: { board: BoardPlace; uri: string; kind: Opening["kind"]; keep?: Keeper; onProblem: (error: unknown) => void }) {
  const navigation = useNavigation();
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
  /** The newest contents, for opening again if the phone ends the page to save memory. */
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

  const ended = () => {
    setShown(false);
    setUnsent(false);
  };
  const open = () => {
    const people = useChats.getState().people.filter((person) => !person.ownerId).map(({ id, name }) => ({ id, name, color: accent }));
    const opening: Opening = {
      kind,
      text: contents.current ?? "",
      id: board.id,
      name: board.title,
      editable: Boolean(keep),
      dark,
      colors,
      me: people.find((person) => person.id === me) ?? { id: me, name: "You", color: accent },
      people,
      canvases: board.canvases(),
    };
    run("open", opening);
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
        return keep && told.title !== board.title ? board.rename?.(told.title) : undefined;
      case "history":
        return setHistory({ canUndo: told.canUndo, canRedo: told.canRedo });
      case "writing":
        return void (told.on && setEditing(true));
      case "link":
        return void (opens.test(told.url) && Linking.openURL(told.url));
      case "file":
        return board.open?.(told.id);
      case "keep":
        return void Promise.resolve(board.keep?.(told.name, told.data) ?? null).catch(() => null).then((saved) => run("answer", told.ask, saved));
      case "asset":
        return void Promise.resolve(board.read?.(told.id) ?? null).catch(() => null).then((data) => run("answer", told.ask, data));
    }
  };

  return (
    <Room>
      <PackedPage
        ref={web}
        page={read ? page : undefined}
        shown={shown}
        onHear={hear}
        onEnded={ended}
        onProblem={onProblem}
      />
    </Room>
  );
}
