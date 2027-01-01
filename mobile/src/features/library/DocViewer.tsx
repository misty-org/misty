import {
  BottomSheet,
  Button,
  IconButton,
  KeyboardPage,
  OptionRow,
  SelectionMenu,
  usePaneWidth,
  type SelectionAction,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import * as Haptics from "expo-haptics";
import { BookOpen, FileText, TableOfContents } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import {
  Linking,
  Pressable,
  ScrollView,
  View,
  useWindowDimensions,
  type GestureResponderEvent,
  type ScrollViewInstance,
} from "react-native";
import {
  docLinkAt,
  drawDocTable,
  layOutDoc,
  type DocInfo,
  type OfficeFile,
  type Place,
  type WideTable,
} from "../../../modules/office";
import { spotOf, useDocWriter } from "./edit/docWriter";
import { DocMarks } from "./edit/DocMarks";
import { DocTools } from "./edit/DocTools";
import { useEditFrame } from "./edit/frame";
import { KeyboardInput, type KeyboardHandle } from "./edit/KeyboardInput";
import type { Keeper } from "./edit/keeper";
import { FileTools, useToolsRoom } from "./FileTools";
import { PageList, PagePicture, paper, type PageView } from "./PageList";
import type { ZoomHandle } from "./ZoomList";

/** Twips to the point that show a document's usual 11pt text as the app's 16pt body text. */
const twips = 13.75;
const opens = /^(https?|mailto|tel):/i;
/** What a finger can hold: an end of the selection, or the corner of a picture. */
type Grip = "start" | "end" | "corner";

/** A document, laid out for this screen and the text size set in iOS, or as its own pages. A tap writes where it lands. */
export function DocViewer({ doc, keep }: { doc: OfficeFile<"docs">; keep?: Keeper }) {
  const { fontScale } = useWindowDimensions();
  const width = usePaneWidth();
  const [info, setInfo] = useState<DocInfo>();
  const [reading, setReading] = useState(true);
  const [page, setPage] = useState(0);
  const [contents, setContents] = useState(false);
  const list = useRef<ZoomHandle>(null);
  const parts = useRef(new Map<string, TableParts>());
  const room = useToolsRoom();

  const writer = useDocWriter(doc, keep, setInfo);
  const { writing, drawn, act, look } = writer;
  const editing = Boolean(writing);
  const keyboard = useRef<KeyboardHandle>(null);
  const view = useRef<PageView>({ x: 0, y: 0, zoom: 1, width, height: 0 });
  const [tall, setTall] = useState(0);
  const [rest, setRest] = useState<PageView>();
  const [menu, setMenu] = useState(false);
  const [held, setHeld] = useState<Grip>();
  const taps = useRef({ at: 0, x: 0, y: 0, count: 0 });

  useEffect(() => {
    let wanted = true;
    const across = Math.round((width * twips) / Math.min(fontScale, 2));
    const gutter = Math.round((18 / width) * across);
    void layOutDoc(
      doc,
      reading ? { width: Math.max(1440, across - gutter * 2), height: 8000, gutter } : undefined,
    )
      // A document that can't be laid out as a column is still shown as its pages.
      .catch(() => doc.opened)
      .then((next) => {
        if (!wanted) return;
        setInfo(next);
        look();
      });
    return () => {
      wanted = false;
    };
  }, [doc, fontScale, look, reading, width]);

  const done = () => {
    keyboard.current?.blur();
    writer.stop();
    setMenu(false);
    void keep?.flush();
  };
  useEditFrame(editing, {
    canUndo: info?.canUndo ?? false,
    canRedo: info?.canRedo ?? false,
    undo: writer.undo,
    redo: writer.redo,
    done,
  });

  const draw = useCallback(
    (index: number, pixels: number, to: string) => doc.drawPage(index, pixels, to),
    [doc],
  );
  const gap = info?.reading ? 0 : 9;
  const top = info?.reading ? 18 : 9;
  const across = width - gap * 2;
  const topOf = (index: number) =>
    info!.pages
      .slice(0, index)
      .reduce((sum, item) => sum + (across * item.height) / item.width + gap, top);
  const scrollTo = (y: number, animated = true) =>
    list.current?.scrollToOffset({ offset: Math.max(0, y * view.current.zoom), animated });

  // Keeps the caret between the header and the keyboard as it moves.
  const caret = writing?.caret;
  const spot =
    caret && !held && info?.pages[caret.page - 1]
      ? `${caret.page} ${caret.y} ${caret.height} ${tall}`
      : undefined;
  useEffect(() => {
    if (!spot || !caret) return;
    const scale = across / info!.pages[caret.page - 1]!.width;
    const { y, zoom, height } = view.current;
    const from = topOf(caret.page - 1) + caret.y * scale;
    const to = from + caret.height * scale;
    if (from < y / zoom + 9) scrollTo(from - 27);
    else if (to > (y + height) / zoom - 18) scrollTo(to + 36 - height / zoom);
    // It follows the caret, not every new layout around it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [spot]);

  const picture = Boolean(writing?.object);
  useEffect(() => {
    if (!editing) return;
    if (picture) keyboard.current?.blur();
    else keyboard.current?.focus();
  }, [editing, picture]);

  if (!info) return null;

  const layout = info.reading ? `${width}x${fontScale}` : "pages";
  const nameOf = (index: number) => `${doc.session}-${layout}-${drawn.pages[index] ?? drawn.all}`;
  const scaleOf = (index: number) => across / info.pages[index]!.width;
  /** The table that scrolls sideways at a height on a page, and how far it is scrolled in twips. */
  const tableAt = (index: number, y: number) =>
    info.pages[index]?.wideTables.find(
      (item) => y >= item.topTwip && y < item.topTwip + item.heightTwip,
    );
  const shiftAt = (index: number, y: number) =>
    (parts.current.get(tableAt(index, y)?.table ?? "")?.x ?? 0) / scaleOf(index);
  /** Brings a place on a page counted from 1 to the top of the screen. */
  const goTo = (number: number, y = 0) => scrollTo(topOf(number - 1) + y * scaleOf(number - 1) - 9);

  /** A tap, in twips on a page counted from 0. */
  const tap = async (index: number, x: number, y: number) => {
    const now = Date.now();
    const last = taps.current;
    const again = now - last.at < 350 && Math.abs(x - last.x) < 250 && Math.abs(y - last.y) < 250;
    const count = again ? (last.count % 3) + 1 : 1;
    taps.current = { at: now, x, y, count };
    const at = { page: index + 1, xTwip: Math.round(x), yTwip: Math.round(y) };
    if (!editing) {
      const link = await docLinkAt(doc, at.page, at.xTwip, at.yTwip);
      if (link?.url && opens.test(link.url)) return void Linking.openURL(link.url);
      if (link?.page) return goTo(link.page);
    }
    if (!keep) return;
    const land = async () => {
      if (count === 1) {
        const ticked = await act("toggleCheck", at);
        if ((ticked?.extra as { ticked?: boolean } | null)?.ticked)
          return void Haptics.selectionAsync();
      }
      writer.begin();
      return act("hitTest", { ...at, word: count === 2, paragraph: count === 3 });
    };
    let answer: Awaited<ReturnType<typeof land>>;
    if (keyboard.current) await keyboard.current.move(async () => after((answer = await land())));
    else answer = await land();
    const next = answer?.writing;
    if (!next) return;
    if (!next.object) keyboard.current?.focus();
    // Tapping the caret where it already is brings the menu, as it does everywhere on the phone.
    const same =
      count === 1 &&
      !next.selected.length &&
      JSON.stringify(next.caret) === JSON.stringify(writing?.caret);
    setMenu(same && !menu);
  };
  const hold = async (index: number, x: number, y: number) => {
    if (!keep) return;
    void Haptics.selectionAsync();
    writer.begin();
    await act("hitTest", {
      page: index + 1,
      xTwip: Math.round(x),
      yTwip: Math.round(y),
      word: true,
    });
  };
  const parted = (index: number, x: number, y: number) => {
    const size = info.pages[index]!;
    return [index, x * size.width, y * size.height] as const;
  };

  /** Where a point on the screen is on the pages, and the other way around. */
  const pageAt = (x: number, y: number) => {
    const { x: left, y: down, zoom } = view.current;
    const under = (y + down) / zoom;
    let index = 0;
    while (index < info.pages.length - 1 && topOf(index + 1) <= under) index++;
    const yTwip = Math.round((under - topOf(index)) / scaleOf(index));
    return {
      page: index + 1,
      xTwip: Math.round(((x + left) / zoom - gap) / scaleOf(index) + shiftAt(index, yTwip)),
      yTwip,
    };
  };
  const onScreen = ({ page: number, x, y }: Pick<Place, "page" | "x" | "y">) => {
    const index = number - 1;
    const now = held ? view.current : (rest ?? view.current);
    return {
      x: ((x - shiftAt(index, y)) * scaleOf(index) + gap) * now.zoom - now.x,
      y: (y * scaleOf(index) + topOf(index)) * now.zoom - now.y,
    };
  };

  const chosen = writing?.selected ?? [];
  const first = chosen[0];
  const final = chosen[chosen.length - 1];
  const object = writing?.object;
  const menuAt = (() => {
    if (!rest || held || !writing) return undefined;
    const from = object ?? first ?? (menu ? writing.caret : undefined);
    const to = object ?? final ?? writing.caret;
    if (!from || !to || !info.pages[from.page - 1] || !info.pages[to.page - 1]) return undefined;
    const start = onScreen(from);
    const end = onScreen({ ...to, y: to.y + to.height });
    if (end.y < 0 || start.y > rest.height) return undefined;
    // A long selection keeps its menu on the part that is in view.
    return {
      x: start.x + (from.width * scaleOf(from.page - 1) * rest.zoom) / 2,
      top: Math.max(start.y, 50),
      bottom: Math.min(end.y, rest.height - 81),
    };
  })();
  const copy = async () => {
    const { text } = ((await act("copyText"))?.extra ?? {}) as { text?: string };
    if (text) await Clipboard.setStringAsync(text);
  };
  const menuActs: SelectionAction[] = [
    ...(first
      ? [
          { label: "Cut", onPress: () => void copy().then(() => act("type", { back: true })) },
          { label: "Copy", onPress: () => void copy() },
        ]
      : []),
    ...(object
      ? [{ label: "Delete", danger: true, onPress: () => void act("deleteObject") }]
      : [
          {
            label: "Paste",
            onPress: () =>
              void Clipboard.getStringAsync()
                .then((text) => (text ? act("pasteText", { text }) : undefined))
                .then(() => setMenu(false)),
          },
          { label: "Select all", onPress: () => void act("selectAll") },
        ]),
    ...(writing?.link && opens.test(writing.link)
      ? [{ label: "Open link", onPress: () => void Linking.openURL(writing.link!) }]
      : []),
  ];

  const marks = (index: number, table?: WideTable) =>
    writing ? (
      <DocMarks
        writing={writing}
        scale={scaleOf(index)}
        shown={(place) =>
          place.page === index + 1 && tableAt(index, place.y)?.table === table?.table
        }
      />
    ) : null;
  return (
    <KeyboardPage
      foot={
        writing ? (
          <DocTools
            doc={doc}
            writer={writer}
            writing={writing}
            onSheet={(open) =>
              open ? keyboard.current?.blur() : setTimeout(() => keyboard.current?.focus(), 300)
            }
          />
        ) : undefined
      }
    >
      <View className="flex-1 overflow-hidden">
        <PageList
          key={String(info.reading)}
          ref={list}
          pages={info.pages}
          name={nameOf}
          draw={draw}
          label="Page"
          gap={gap}
          top={top}
          room={room}
          still={Boolean(held)}
          over={(index, _, pixels) => (
            <>
              {marks(index)}
              {info.pages[index]!.wideTables.map((table) => (
                <WideTableView
                  key={table.table}
                  doc={doc}
                  index={index}
                  table={table}
                  name={nameOf(index)}
                  scale={scaleOf(index)}
                  pixels={pixels}
                  parts={parts.current}
                  onTap={(x, y) => void tap(index, x, y)}
                  onHold={(x, y) => void hold(index, x, y)}
                >
                  {marks(index, table)}
                </WideTableView>
              ))}
            </>
          )}
          onTap={(index, x, y) => void tap(...parted(index, x, y))}
          onHold={keep && ((index, x, y) => void hold(...parted(index, x, y)))}
          onBelow={
            // In a short document, the blank paper under the words writes at their end.
            keep && info.reading
              ? (x) => {
                  const last = info.pages.length - 1;
                  void tap(last, x * info.pages[last]!.width, info.pages[last]!.height);
                }
              : undefined
          }
          onPage={setPage}
          onView={(now) => {
            view.current = now;
            if (now.height !== tall) setTall(now.height);
          }}
          onRest={editing ? setRest : undefined}
        />
        {writing && (rest || held) ? (
          <View pointerEvents="box-none" className="absolute inset-0">
            {object || held === "corner" ? (
              <Grips
                key="corner"
                at={
                  object
                    ? [
                        {
                          grip: "corner",
                          ...onScreen({
                            page: object.page,
                            x: object.x + object.width,
                            y: object.y + object.height,
                          }),
                        },
                      ]
                    : []
                }
                onHeld={setHeld}
                onMove={() => undefined}
                onDrop={(_, from, to) => {
                  if (!object) return;
                  const scale = scaleOf(object.page - 1) * view.current.zoom;
                  const wide = Math.max(200, object.width + (to.x - from.x) / scale);
                  void act("scaleObject", { by: wide / object.width });
                }}
              />
            ) : first && final ? (
              <Grips
                key="ends"
                at={[
                  { grip: "start", ...onScreen({ ...first, y: first.y + first.height / 2 }) },
                  {
                    grip: "end",
                    ...onScreen({
                      ...final,
                      x: final.x + final.width,
                      y: final.y + final.height / 2,
                    }),
                  },
                ]}
                onHeld={(grip) => {
                  setHeld(grip);
                  if (grip) void act("holdEnd", { end: grip === "end" });
                }}
                onMove={async (_, to) => {
                  const { y, height, zoom } = view.current;
                  if (to.y < 27) scrollTo(y / zoom - 18, false);
                  else if (to.y > height - 27) scrollTo(y / zoom + 18, false);
                  await act("hitTest", { ...pageAt(to.x, to.y), extend: true });
                }}
              />
            ) : null}
            {menuAt ? <SelectionMenu at={menuAt} across={width} actions={menuActs} /> : null}
          </View>
        ) : null}
        {writing ? null : (
          <FileTools
            words={
              info.reading
                ? undefined
                : `${Math.min(page + 1, info.pages.length)} of ${info.pages.length}`
            }
          >
            {info.outline.length > 1 ? (
              <IconButton
                label="Contents"
                icon={TableOfContents}
                onPress={() => setContents(true)}
              />
            ) : null}
            <IconButton
              label={reading ? "Show as pages" : "Show for reading"}
              icon={reading ? FileText : BookOpen}
              onPress={() => {
                setPage(0);
                setReading(!reading);
              }}
            />
          </FileTools>
        )}
      </View>
      {writing ? (
        <KeyboardInput
          ref={keyboard}
          onWork={keep?.hold}
          label="Document"
          spot={spotOf(writing)}
          onReplace={async (start, end, text) => after(await act("type", { start, end, text }))}
          onSelect={async (start, end) => after(await act("select", { start, end }))}
          onBack={async () => after(await act("type", { back: true }))}
        />
      ) : null}
      <BottomSheet
        open={contents}
        onClose={() => setContents(false)}
        title="Contents"
        footer={
          <Button
            size="lg"
            variant="secondary"
            label="Close"
            onPress={() => setContents(false)}
            className="mx-3 mt-2"
          />
        }
      >
        {info.outline.map((item, index) => (
          <View key={index} style={{ paddingLeft: Math.min(3, Math.max(0, item.level - 1)) * 18 }}>
            <OptionRow
              label={item.text}
              onPress={() => {
                setContents(false);
                goTo(item.page, item.y);
              }}
            />
          </View>
        ))}
      </BottomSheet>
    </KeyboardPage>
  );
}

const after = (answer: Awaited<ReturnType<OfficeFile<"docs">["act"]>> | undefined) =>
  answer && spotOf(answer.writing);

type Point = { x: number; y: number };

/** What a finger drags over the pages, drawn by the pages themselves. A grip stays held while its place moves. */
function Grips({
  at,
  onHeld,
  onMove,
  onDrop,
}: {
  at: readonly (Point & { grip: Grip })[];
  onHeld: (grip?: Grip) => void;
  onMove: (grip: Grip, to: Point) => unknown;
  onDrop?: (grip: Grip, from: Point, to: Point) => void;
}) {
  const drag = useRef<{ from: Point; finger: Point; to: Point; next?: Point; busy: boolean }>(
    undefined,
  );
  const finger = ({ nativeEvent }: GestureResponderEvent) => ({
    x: nativeEvent.pageX,
    y: nativeEvent.pageY,
  });
  /** One step at a time: while the engine answers, only the last place counts. */
  const move = async (grip: Grip) => {
    const now = drag.current;
    if (!now || now.busy) return;
    now.busy = true;
    while (now.next) {
      const to = now.next;
      now.next = undefined;
      await onMove(grip, to);
    }
    now.busy = false;
  };
  return at.map(({ grip, x, y }) => (
    <View
      key={grip}
      accessible
      accessibilityLabel={
        { start: "Start of the selection", end: "End of the selection", corner: "Size" }[grip]
      }
      onStartShouldSetResponder={() => true}
      onResponderTerminationRequest={() => false}
      onResponderGrant={(event) => {
        drag.current = { from: { x, y }, finger: finger(event), to: { x, y }, busy: false };
        onHeld(grip);
      }}
      onResponderMove={(event) => {
        const now = drag.current;
        if (!now) return;
        const to = finger(event);
        now.to = { x: now.from.x + to.x - now.finger.x, y: now.from.y + to.y - now.finger.y };
        now.next = now.to;
        void move(grip);
      }}
      onResponderRelease={() => {
        const now = drag.current;
        if (now) onDrop?.(grip, now.from, now.to);
        onHeld(undefined);
      }}
      onResponderTerminate={() => onHeld(undefined)}
      style={{
        left: x - (grip === "start" ? 31.5 : 13.5),
        top: y - (grip === "corner" ? 22.5 : 27),
        width: 45,
        height: grip === "corner" ? 45 : 54,
      }}
      className="absolute"
    />
  ));
}

/** One table's parts on screen. A long table crosses pages, and the part under the finger moves the rest. */
type TableParts = { views: Set<ScrollViewInstance>; held?: ScrollViewInstance | null; x?: number };

type WideTableProps = {
  doc: OfficeFile<"docs">;
  index: number;
  table: WideTable;
  name: string;
  /** Points to the twip. */
  scale: number;
  pixels: number;
  parts: Map<string, TableParts>;
  /** Where it was touched, in twips on its page. */
  onTap: (x: number, y: number) => void;
  onHold: (x: number, y: number) => void;
  /** What lies over the page here, and scrolls with the table. */
  children?: ReactNode;
};

/** A table wider than the column, scrolling sideways over the page it is on. */
function WideTableView({
  doc,
  index,
  table,
  name,
  scale,
  pixels,
  parts,
  onTap,
  onHold,
  children,
}: WideTableProps) {
  const own = useRef<ScrollViewInstance>(null);
  const { table: id } = table;
  useEffect(() => {
    const view = own.current;
    if (!view) return;
    const same = parts.get(id) ?? { views: new Set() };
    parts.set(id, same);
    same.views.add(view);
    return () => void same.views.delete(view);
  }, [id, parts]);
  const draw = useCallback(
    (at: number, width: number, to: string) => drawDocTable(doc, at, id, width, to),
    [doc, id],
  );
  const at = ({ nativeEvent: { locationX, locationY } }: GestureResponderEvent) =>
    [locationX / scale, locationY / scale + table.topTwip] as const;
  return (
    <ScrollView
      ref={own}
      keyboardShouldPersistTaps="handled"
      horizontal
      bounces={false}
      scrollEventThrottle={16}
      onScrollBeginDrag={() => {
        const same = parts.get(id);
        if (same) same.held = own.current;
      }}
      onScroll={(event) => {
        const { x } = event.nativeEvent.contentOffset;
        const same = parts.get(id);
        if (same) same.x = x;
        if (same?.held === own.current)
          for (const part of same.views)
            if (part !== own.current) part.scrollTo({ x, animated: false });
      }}
      accessibilityLabel="Table"
      style={{
        position: "absolute",
        left: 0,
        right: 0,
        top: table.topTwip * scale,
        height: table.heightTwip * scale,
      }}
      contentContainerStyle={{ width: table.scrollWidthTwip * scale + 18, backgroundColor: paper }}
    >
      <Pressable
        accessible={false}
        onPress={(event) => onTap(...at(event))}
        onLongPress={(event) => onHold(...at(event))}
        style={{ width: table.scrollWidthTwip * scale, height: table.heightTwip * scale }}
      >
        <PagePicture
          name={`${name}-${id}`}
          index={index}
          width={pixels}
          ratio={table.scrollWidthTwip / table.heightTwip}
          draw={draw}
        />
      </Pressable>
      <View
        pointerEvents="none"
        style={{ position: "absolute", left: 0, top: -table.topTwip * scale }}
      >
        {children}
      </View>
    </ScrollView>
  );
}
