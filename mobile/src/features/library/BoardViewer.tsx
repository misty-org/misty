import { KeyboardPage, useThemeColor } from "@misty-ui/mobile";
import { useNavigation, usePreventRemove, type NavigationAction } from "@react-navigation/native";
import { File } from "expo-file-system";
import type { RoomPerson } from "@misty/live/realtime/roomPeople";
import { Fragment, useEffect, useRef, useState } from "react";
import { AppState, Linking, Platform, useColorScheme } from "react-native";
import { me, useChats } from "@/state/chatStore";
import { useLibrary } from "@/state/libraryStore";
import { joinRoom, type RoomLink } from "@/state/roomSocket";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/app/shell/PackedPage";
import page from "../../../assets/boards/boards.html";
import type {
  Listed,
  NewKind,
  Opening,
  RoomHeard,
  Told,
} from "../../../web/boards/src/bridge";
import { useEditFrame } from "./edit/frame";
import type { Keeper } from "./edit/keeper";

/** What a board is called, and what it reaches where it is kept. What isn't given isn't there. */
export type BoardPlace = {
  id: string;
  title: string;
  /** Its emoji. */
  icon?: string;
  /** It holds pages, and shows them. */
  notebook?: boolean;
  /** What else is in the Library, for the pages it shows and links to. */
  library: () => Listed[];
  rename?: (title: string) => void;
  /** Gives it another emoji. */
  mark?: (icon: string) => void;
  /** Makes something new next to it. */
  make?: (kind: NewKind) => Promise<string>;
  /** Opens a file it links to. */
  open?: (id: string) => void;
  /** Keeps a file that was dropped into it, from base64. */
  keep?: (name: string, data: string) => Promise<{ id: string; name: string }>;
  /** A file it shows, as a data address. */
  read?: (id: string) => Promise<string | null>;
};

/** Where a file is edited together with others, and what the page shows of that. */
export type FileRoom = {
  spaceId: string;
  fileId: string;
  onPeople: (people: RoomPerson[]) => void;
  /** Their changes arrive by themselves while it is live, so new versions needn't be opened. */
  onLive: (on: boolean) => void;
  onNotice: (text: string) => void;
};

const toBase64 = (bytes: Uint8Array) => {
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x2000)
    text += String.fromCharCode(...bytes.subarray(at, at + 0x2000));
  return btoa(text);
};
const fromBase64 = (text: string) => Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));

const opens = /^(https?|mailto|tel):/i;
/** How long leaving waits for a page that doesn't answer. */
const patience = 1500;
/** A web page on iOS makes room for the keyboard itself. This goes around the whole page, because it measures from what holds it. */
const Room = Platform.OS === "ios" ? Fragment : KeyboardPage;

/** A page or a whiteboard, in the desktop's own editor on a page packed into the app. The page has no network and no other files. */
export function BoardViewer({
  board,
  room,
  uri,
  kind,
  keep,
  onProblem,
}: {
  board: BoardPlace;
  room?: FileRoom;
  uri: string;
  kind: Opening["kind"];
  keep?: Keeper;
  onProblem: (error: unknown) => void;
}) {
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

  /** The sockets of the page's room. It has no network of its own. */
  const [links] = useState(() => new Map<number, RoomLink>());
  const leaveRooms = () => {
    for (const link of links.values()) link.leave();
    links.clear();
    room?.onPeople([]);
    room?.onLive(false);
  };
  const leave = useRef(leaveRooms);
  useEffect(() => {
    leave.current = leaveRooms;
  });
  useEffect(() => () => leave.current(), []);

  const run = (what: keyof Window["misty"], ...values: unknown[]) =>
    web.current?.run(what, ...values);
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
  // The page shows titles, emojis and the pages of a notebook as they are now.
  const files = useLibrary((state) => state.files);
  const current = useRef(board);
  useEffect(() => {
    current.current = board;
  });
  useEffect(() => {
    if (shown && kind === "page") run("library", current.current.library(), current.current.icon);
  }, [files, kind, shown]);
  useEditFrame(Boolean(keep && editing && kind === "page"), {
    ...history,
    undo: () => run("undo"),
    redo: () => run("redo"),
    done: () =>
      finish(() => {
        setEditing(false);
        void keep?.flush();
      }),
  });

  const inRoom = (told: Extract<Told, { type: "room" }>) => {
    if (!room) return;
    const hears = (heard: RoomHeard) => run("room", told.room, heard);
    const link = links.get(told.room);
    switch (told.act) {
      case "join": {
        const made = joinRoom(
          room.spaceId,
          { file: room.fileId, gc: true },
          {
            opened: (message) => hears({ type: "opened", message }),
            text: (message) => hears({ type: "text", message }),
            frame: (bytes) => hears({ type: "frame", data: toBase64(bytes) }),
            closed: (code, reason) => {
              links.delete(told.room);
              hears({ type: "closed", code, reason });
            },
          },
          told.url,
        );
        return void links.set(told.room, made);
      }
      case "frame":
        return link?.sendFrame(fromBase64(told.data));
      case "text":
        return link?.sendText(told.message);
      case "leave":
        links.delete(told.room);
        return link?.leave();
    }
  };

  const ended = () => {
    leaveRooms();
    setShown(false);
    setUnsent(false);
  };
  const open = () => {
    const people = useChats
      .getState()
      .people.filter((person) => !person.ownerId)
      .map(({ id, name }) => ({ id, name, color: accent }));
    const opening: Opening = {
      kind,
      text: contents.current ?? "",
      id: board.id,
      name: board.title,
      editable: Boolean(keep),
      live: Boolean(room),
      dark,
      colors,
      me: people.find((person) => person.id === me) ?? { id: me, name: "You", color: accent },
      people,
      icon: board.icon,
      notebook: board.notebook,
      library: board.library(),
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
      case "icon":
        return board.mark?.(told.icon);
      case "make":
        return void Promise.resolve(board.make?.(told.kind) ?? null)
          .catch(() => null)
          .then((made) => run("answer", told.ask, made));
      case "file":
        return board.open?.(told.id);
      case "keep":
        return void Promise.resolve(board.keep?.(told.name, told.data) ?? null)
          .catch(() => null)
          .then((saved) => run("answer", told.ask, saved));
      case "live":
        return room?.onLive(told.on);
      case "people":
        return room?.onPeople(told.people);
      case "notice":
        return room?.onNotice(told.text);
      case "room":
        return inRoom(told);
      case "asset":
        return void Promise.resolve(board.read?.(told.id) ?? null)
          .catch(() => null)
          .then((data) => run("answer", told.ask, data));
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
