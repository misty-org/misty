import { Button, IconButton, KeyboardPage, TextField, usePaneWidth } from "@misty-ui/mobile";
import * as Haptics from "expo-haptics";
import { StatusBar } from "expo-status-bar";
import { Play } from "lucide-react-native";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  FlatList,
  Keyboard,
  Modal,
  PixelRatio,
  Pressable,
  View,
  useWindowDimensions,
  type TextInputInstance,
  type ViewInstance,
} from "react-native";
import type { OfficeFile, SlideShape } from "../../../modules/office";
import { useEditFrame } from "./edit/frame";
import { useFreshKeyboard } from "./edit/freshKeyboard";
import { KeyboardInput, type KeyboardHandle } from "./edit/KeyboardInput";
import type { Keeper } from "./edit/keeper";
import {
  fromField,
  spotOf,
  toCount,
  useSlideWriter,
  wordAt,
  type Scene,
  type SlideWriter,
} from "./edit/slideWriter";
import { useSortedKeys } from "./edit/nextWords";
import { SlideMarks, within, type Box } from "./edit/SlideMarks";
import { SlideTools } from "./edit/SlideTools";
import { FileTools, useToolsRoom } from "./FileTools";
import { PageList, PagePicture, type DrawPage, type PageView } from "./PageList";
import type { ZoomHandle } from "./ZoomList";

const gap = 13.5;

/** A deck as its slides in order with their notes. A tap edits a slide where it is, and Play shows it across the whole phone. */
export function SlidesViewer({
  deck,
  format,
  keep,
}: {
  deck: OfficeFile<"slides">;
  /** What it is saved as. */ format: string;
  keep?: Keeper;
}) {
  const writer = useSlideWriter(deck, format, keep);
  const { info, scene, choose, act, ask, nameOf } = writer;
  const { width, height, slides } = info;
  const screen = usePaneWidth();
  const [page, setPage] = useState(0);
  const [showing, setShowing] = useState<number>();
  // iOS keeps the status bar as it was if it is hidden before the slideshow is up.
  const [shown, setShown] = useState(false);
  const stop = () => {
    setShown(false);
    setShowing(undefined);
  };
  const [still, setStill] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [tall, setTall] = useState(0);
  /** Counts the cells that were tapped. Each has a field of its own, and Enter goes on in it. */
  const [cellTaps, setCellTaps] = useState(0);
  const room = useToolsRoom();
  const draw = useCallback(
    (index: number, pixels: number, to: string) => deck.drawPage(index, pixels, to),
    [deck],
  );
  const pages = useMemo(
    () => slides.map(({ notes, hidden }) => ({ width, height, note: notes, hidden })),
    [height, slides, width],
  );

  const list = useRef<ZoomHandle>(null);
  const area = useRef<ViewInstance>(null);
  const edited = useRef<ViewInstance>(null);
  const view = useRef<PageView>({ x: 0, y: 0, zoom: 1, width: screen, height: 0 });
  const keyboard = useRef<KeyboardHandle>(null);
  const field = useRef<TextInputInstance>(null);
  const taps = useRef({ at: 0, x: 0, y: 0, count: 0 });
  const scale = (screen - gap * 2) / width;

  const { at, shape, words, cell } = scene ?? {};
  const writing = Boolean(words);
  const editing = Boolean(scene);
  useEffect(() => {
    if (writing) keyboard.current?.focus();
  }, [writing]);

  const done = () => {
    Keyboard.dismiss();
    void choose({});
    void keep?.flush();
  };
  useEditFrame(editing, {
    canUndo: info.canUndo,
    canRedo: info.canRedo,
    undo: writer.undo,
    redo: writer.redo,
    done,
  });

  // Keeps what is written between the header and the keyboard.
  const caret = words?.caret;
  const spot = still
    ? undefined
    : caret
      ? `${at} ${caret.join()} ${tall}`
      : cell && shape
        ? `${at} ${shape.node} ${cell.row} ${tall}`
        : undefined;
  useEffect(() => {
    if (!spot || !shape) return;
    const table = shape.table;
    const from = caret
      ? Math.min(caret[1], caret[3])
      : shape.y + shape.height * (table?.rows[cell?.row ?? 0] ?? 0);
    const to = caret
      ? Math.max(caret[1], caret[3])
      : shape.y + shape.height * (table?.rows[(cell?.row ?? 0) + 1] ?? 1);
    edited.current?.measureInWindow((_x, top, _w, high) =>
      area.current?.measureInWindow((_left, start, _wide, long) => {
        const first = top + (from / height) * high;
        const last = top + (to / height) * high;
        const by =
          first < start + 9
            ? first - start - 27
            : last > start + long - 18
              ? last - start - long + 36
              : 0;
        if (by)
          list.current?.scrollToOffset({
            offset: Math.max(0, view.current.y + by),
            animated: true,
          });
      }),
    );
    // It follows the caret, not every change around it.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [spot]);

  /** Where a tap in a shape writes: a word on the second tap, everything on the third. */
  const writeAt = async (
    index: number,
    target: SlideShape,
    x: number,
    y: number,
    count: number,
  ) => {
    const { part, node, length } = target;
    const land = async () => {
      const answer = (await ask("text_offset_near", { slide: index, part, node, x, y })) as
        { offset?: number } | undefined;
      const place = answer?.offset ?? length ?? 0;
      let next = await choose({
        at: index,
        node,
        range: count === 3 ? { start: 0, end: length ?? 0 } : { start: place, end: place },
      });
      if (count === 2 && next?.words)
        next = await choose({ at: index, node, range: wordAt(next.words.text, place) });
      return next?.words && spotOf(index, node, next.words);
    };
    if (keyboard.current) await keyboard.current.move(land);
    else await land();
    keyboard.current?.focus();
  };
  /** A tap, in the slide's own measure. The first one chooses a shape, and the next writes in it. */
  const tap = async (index: number, x: number, y: number) => {
    const last = taps.current;
    const now = Date.now();
    const again = now - last.at < 350 && Math.hypot(x - last.x, y - last.y) * scale < 18;
    const count = again ? (last.count % 3) + 1 : 1;
    taps.current = { at: now, x, y, count };
    if (cell) field.current?.blur();
    let current = scene;
    if (current?.at !== index) current = await choose({ at: index });
    if (!current) return;
    const chosen = current.shape;
    // What is chosen already gets the tap first, even behind something else.
    const slop = 9 / scale;
    const front = [...current.parts.shapes].reverse();
    const hit =
      chosen && within(chosen, { x, y })
        ? chosen
        : (front.find((item) => within(item, { x, y })) ??
          front.find((item) => within(item, { x, y }, slop)));
    if (!hit) return void choose({ at: index });
    if (hit.table) {
      const part = within(hit, { x, y }, slop)!;
      const row = Math.max(
        0,
        hit.table.rows.findLastIndex((edge) => edge <= part.y),
      );
      const col = Math.max(
        0,
        hit.table.cols.findLastIndex((edge) => edge <= part.x),
      );
      const next = await choose({
        at: index,
        node: hit.node,
        cell:
          hit.node === chosen?.node
            ? {
                row: Math.min(row, hit.table.rows.length - 2),
                col: Math.min(col, hit.table.cols.length - 2),
              }
            : undefined,
      });
      if (next?.cell) setCellTaps((taps) => taps + 1);
      return;
    }
    // An empty place has nothing to choose it for but writing.
    if (hit.length !== null && (hit.node === chosen?.node || (hit.placeholder && hit.length === 0)))
      return void writeAt(index, hit, x, y, count);
    void choose({ at: index, node: hit.node });
  };
  const hold = async (index: number, x: number, y: number) => {
    const current = scene?.at === index ? scene : await choose({ at: index });
    const hit =
      current &&
      [...current.parts.shapes].reverse().find((item) => item.length && within(item, { x, y }));
    if (!hit) return;
    void Haptics.selectionAsync();
    await writeAt(index, hit, x, y, 2);
  };
  const place = (box: Box) =>
    act(
      "set_transform",
      {
        node: shape!.node,
        x: Math.round(box.x),
        y: Math.round(box.y),
        cx: Math.round(box.width),
        cy: Math.round(box.height),
        rotation: Math.round(shape!.rotation * 60_000),
      },
      () => ({ at, node: shape!.node, cell }),
    );
  /** Takes one end of the selection to a point, and never past the other. */
  const pullEnd = async (end: "start" | "end", to: { x: number; y: number }) => {
    const { at, shape, words } = writer.latest.current ?? {};
    if (!shape || !words) return;
    const { part, node } = shape;
    const { offset } = ((await ask("text_offset_near", { slide: at, part, node, ...to })) ??
      {}) as { offset?: number };
    if (offset === undefined) return;
    const { start, end: stop } = words;
    await choose({
      at,
      node,
      range:
        end === "start"
          ? { start: Math.min(offset, stop - 1), end: stop }
          : { start, end: Math.max(offset, start + 1) },
    });
  };

  const write = async (start: number, end: number, text: string) => {
    const { at, shape, words } = writer.latest.current ?? {};
    if (at === undefined || !shape || !words) return undefined;
    const { part, node } = shape;
    const shown = spotOf(at, node, words).text;
    const from = toCount(shown, start);
    const to = toCount(shown, end);
    const put = fromField(text);
    const next = from + [...put].length;
    const after = await act(
      put ? "text_insert" : "text_delete",
      { slide: at, part, node, start: from, end: to, text: put, typing: true },
      () => ({ at, node, range: { start: next, end: next } }),
    );
    return after?.words && spotOf(at, node, after.words);
  };
  const select = async (start: number, end: number) => {
    const { at, shape, words } = writer.latest.current ?? {};
    if (at === undefined || !shape || !words) return undefined;
    const shown = spotOf(at, shape.node, words).text;
    const after = await choose({
      at,
      node: shape.node,
      range: { start: toCount(shown, start), end: toCount(shown, end) },
    });
    return after?.words && spotOf(at, shape.node, after.words);
  };

  return (
    <KeyboardPage
      foot={
        scene ? (
          <>
            {shape?.table && cell ? (
              <CellField
                key={`${at} ${shape.node} ${cellTaps}`}
                ref={field}
                pending={writer.pending}
                cells={shape.table.cells}
                first={cell}
                onEnter={(from, to, text) => {
                  const next = { at, node: shape.node, cell: to };
                  return text === undefined
                    ? choose(next)
                    : act("set_table_cell_text", { node: shape.node, ...from, text }, () => next);
                }}
                onLeave={(from, text) =>
                  act("set_table_cell_text", { slide: scene.at, node: shape.node, ...from, text })
                }
              />
            ) : null}
            <SlideTools
              writer={writer}
              scene={scene}
              onSheet={(open) =>
                open ? keyboard.current?.blur() : setTimeout(() => keyboard.current?.focus(), 300)
              }
              onSlide={(index) =>
                setTimeout(
                  () =>
                    list.current?.scrollToIndex({
                      index: Math.min(index, slides.length),
                      viewPosition: 0.3,
                      animated: true,
                    }),
                  120,
                )
              }
            />
          </>
        ) : undefined
      }
    >
      <View ref={area} className="flex-1 overflow-hidden">
        <PageList
          ref={list}
          pages={pages}
          name={nameOf}
          draw={draw}
          label="Slide"
          gap={gap}
          room={room}
          still={still}
          onTap={(index, x, y) =>
            keep ? void tap(index, x * width, y * height) : setShowing(index)
          }
          onHold={keep && ((index, x, y) => void hold(index, x * width, y * height))}
          onPage={setPage}
          onView={(now) => {
            view.current = now;
            if (now.height !== tall) setTall(now.height);
          }}
          onRest={editing ? (now) => now && setZoom(now.zoom) : undefined}
          over={(index) =>
            scene?.at === index ? (
              <View
                ref={edited}
                pointerEvents="box-none"
                style={{ position: "absolute", left: 0, top: 0, right: 0, height: height * scale }}
              >
                <View
                  pointerEvents="none"
                  style={{ borderRadius: 5, borderWidth: 1 / zoom }}
                  className="absolute inset-0 border-tone-blue opacity-50"
                />
                <SlideMarks
                  scene={scene}
                  scale={scale}
                  zoom={zoom}
                  onHeld={setStill}
                  onPlace={place}
                  onTap={({ x, y }) => void tap(index, x, y)}
                  onEnd={pullEnd}
                />
              </View>
            ) : null
          }
        />
        {editing ? null : (
          <FileTools words={`${Math.min(page + 1, slides.length)} of ${slides.length}`}>
            <IconButton
              label="Play"
              icon={Play}
              onPress={() => setShowing(Math.min(page, slides.length - 1))}
            />
          </FileTools>
        )}
      </View>
      {scene && shape && words ? (
        <KeyboardInput
          ref={keyboard}
          onWork={keep?.hold}
          label="Words on the slide"
          spot={spotOf(scene.at, shape.node, words)}
          onReplace={write}
          onSelect={select}
          onBack={async () => spotOf(scene.at, shape.node, words)}
        />
      ) : null}
      <Modal
        visible={showing !== undefined}
        animationType="fade"
        supportedOrientations={["portrait"]}
        statusBarTranslucent
        navigationBarTranslucent
        onShow={() => setShown(true)}
        onRequestClose={stop}
      >
        {shown ? <StatusBar hidden /> : null}
        <Show
          nameOf={nameOf}
          slides={slides}
          shape={width / height}
          first={showing ?? 0}
          draw={draw}
          onClose={stop}
        />
      </Modal>
    </KeyboardPage>
  );
}

type Cell = NonNullable<Scene["cell"]>;

/** The words of one cell of a table. Enter goes to the cell below, and what is left is kept too. */
function CellField({
  ref,
  pending,
  cells,
  first,
  onEnter,
  onLeave,
}: {
  ref: React.Ref<TextInputInstance>;
  /** Told how to put the typed words in their cell, for whatever changes the table next. */
  pending: SlideWriter["pending"];
  cells: readonly (readonly string[])[];
  first: Cell;
  /** `text` is given when it was changed. */
  onEnter: (from: Cell, to: Cell, text?: string) => Promise<unknown>;
  onLeave: (cell: Cell, text: string) => Promise<unknown>;
}) {
  const keys = useSortedKeys();
  const [now, setNow] = useState<{ cell: Cell; typed?: string }>({ cell: first });
  const textOf = ({ row, col }: Cell) => cells[row]?.[col] ?? "";
  const shown = now.typed ?? textOf(now.cell);
  const heard = useFreshKeyboard(shown);
  // Enter can come before the last letter is drawn, so what is kept is read from here.
  const last = useRef({ now, textOf, onLeave });
  useEffect(() => {
    last.current.textOf = textOf;
    last.current.onLeave = onLeave;
  });
  const go = (next: { cell: Cell; typed?: string }) => {
    last.current.now = next;
    setNow(next);
  };
  /** The typed words are on their way to the table. The field shows them until it can show the table's own. */
  const sent = (work: Promise<unknown>, cell: Cell) => {
    const here = { cell };
    last.current.now = here;
    void work.then(() => last.current.now === here && setNow(here));
  };
  const enter = () => {
    const { cell, typed } = last.current.now;
    const text = typed === textOf(cell) ? undefined : typed;
    if (cell.row + 1 < cells.length) {
      const below = { ...cell, row: cell.row + 1 };
      keys.left(typed ?? textOf(cell));
      keys.came(textOf(below));
      go({ cell: below });
      void onEnter(cell, below, text);
    } else {
      last.current.now = { cell };
      sent(onEnter(cell, cell, text), cell);
    }
  };
  useEffect(() => {
    const put = () => {
      const { now, textOf, onLeave } = last.current;
      if (now.typed === undefined) return;
      last.current.now = { cell: now.cell };
      if (now.typed !== textOf(now.cell)) sent(onLeave(now.cell, now.typed), now.cell);
    };
    pending.current = put;
    return () => {
      put();
      if (pending.current === put) pending.current = undefined;
    };
  }, [pending]);
  return (
    <View className="flex-row items-center gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2 pb-1">
      <TextField
        ref={ref}
        label="Empty"
        accessibilityLabel="Cell"
        value={shown}
        onChangeText={(text) => {
          heard(text);
          go({ cell: last.current.now.cell, typed: keys.read(text) });
        }}
        autoFocus
        submitBehavior="submit"
        returnKeyType="next"
        onSubmitEditing={enter}
        className="min-w-0 flex-1"
      />
      <Button size="lg" variant="primary" label="Enter" onPress={enter} />
    </View>
  );
}

/** The slides one at a time, turned on their side to fill the phone. A swipe goes to the next, a tap ends it. */
function Show({
  nameOf,
  slides,
  shape,
  first,
  draw,
  onClose,
}: {
  nameOf: (index: number) => string;
  slides: readonly { hidden: boolean }[];
  shape: number;
  first: number;
  draw: DrawPage;
  onClose: () => void;
}) {
  const { width, height } = useWindowDimensions();
  const across = Math.min(height, width * shape);
  // A hidden slide is left out, unless it is the one that was opened.
  const shown = slides.flatMap(({ hidden }, index) => (hidden && index !== first ? [] : index));
  return (
    <FlatList
      data={shown}
      keyExtractor={String}
      pagingEnabled
      initialScrollIndex={Math.max(0, shown.indexOf(first))}
      getItemLayout={(_, index) => ({ length: height, offset: height * index, index })}
      initialNumToRender={1}
      windowSize={3}
      showsVerticalScrollIndicator={false}
      // A slide is shown on black, whatever the theme.
      style={{ backgroundColor: "#000000" }}
      renderItem={({ item }) => (
        <Pressable
          accessibilityLabel={`Slide ${item + 1} of ${slides.length}`}
          accessibilityHint="Closes the slide"
          onPress={onClose}
          style={{ width, height, alignItems: "center", justifyContent: "center" }}
        >
          <View style={{ width: across, height: across / shape, transform: [{ rotate: "90deg" }] }}>
            <PagePicture
              name={nameOf(item)}
              index={item}
              width={Math.round(across * PixelRatio.get())}
              ratio={shape}
              draw={draw}
            />
          </View>
        </Pressable>
      )}
    />
  );
}
