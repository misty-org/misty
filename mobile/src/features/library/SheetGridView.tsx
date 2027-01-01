import { Press, SelectionMenu, Text, cn, type SelectionAction } from "@misty-ui/mobile";
import * as Haptics from "expo-haptics";
import { Image } from "expo-image";
import { useEffect, useMemo, useRef, useState } from "react";
import { PixelRatio, View, useWindowDimensions } from "react-native";
import { Gesture, GestureDetector } from "react-native-gesture-handler";
import Animated, {
  useAnimatedReaction,
  useAnimatedStyle,
  useFrameCallback,
  useSharedValue,
} from "react-native-reanimated";
import { scheduleOnRN } from "react-native-worklets";
import { drawSheet, type OfficeFile, type SheetGrid } from "../../../modules/office";
import { pictureFile } from "./contents";
import { GridScroller, useGridScroller } from "./GridScroller";
import { paper } from "./PageList";

/** A tile's side in the sheet's own points. */
const side = 256;

/** "A" for the first column, "AA" after "Z". */
export const columnName = (col: number): string =>
  (col < 26 ? "" : columnName(Math.floor(col / 26) - 1)) + String.fromCharCode(65 + (col % 26));

/** The line a distance falls on. */
function lineAt(starts: readonly number[], at: number) {
  let low = 0;
  let high = starts.length - 2;
  while (low < high) {
    const middle = Math.ceil((low + high) / 2);
    if (starts[middle]! <= at) low = middle;
    else high = middle - 1;
  }
  return low;
}

/** Cells picked together, both ends included. */
export type Cells = { row: number; col: number; endRow: number; endCol: number };

/** How near a finger has to be to a corner of the picked cells to hold it. */
const near = 24;
/** How close to the edge a dragged corner scrolls the sheet. */
const edge = 36;

type Range = { x0: number; x1: number; y0: number; y1: number };

/**
 * One sheet under its column letters and row numbers, drawn in tiles as they come into view. Its
 * frozen rows and columns stay put unless they would take most of the screen.
 */
export function SheetGridView({
  book,
  sheet,
  grid,
  revision,
  picked,
  onCell,
  onPick,
  onHold,
  actions,
}: {
  book: OfficeFile<"sheets">;
  sheet: number;
  grid: SheetGrid;
  revision: number;
  picked?: Cells;
  onCell: (row: number, col: number) => void;
  /** Picks several cells at once. Without it, only one can be. */
  onPick?: (cells: Cells) => void;
  /** A cell was held, which brings up `actions` beside it. */
  onHold?: (row: number, col: number) => void;
  actions?: readonly SelectionAction[];
}) {
  const { fontScale } = useWindowDimensions();
  // In sixteenths, a tile is a whole number of pixels, so no seams show between them.
  const zoom = Math.round(Math.min(1.75, Math.max(1, fontScale)) * 16) / 16;
  const tile = side * zoom;
  const cols = useMemo(() => grid.cols.map((at) => at * zoom), [grid, zoom]);
  const rows = useMemo(() => grid.rows.map((at) => at * zoom), [grid, zoom]);
  const width = cols[cols.length - 1]!;
  const height = rows[rows.length - 1]!;
  const head = 24 * zoom;
  const gutter = (14 + String(rows.length - 1).length * 8) * zoom;

  const [size, setSize] = useState({ width: 0, height: 0 });
  const frozen = (at: number, most: number) => (at < most * 0.6 ? at : 0);
  const stillX = frozen(cols[grid.frozenCols] ?? 0, size.width);
  const stillY = frozen(rows[grid.frozenRows] ?? 0, size.height);

  const x = useSharedValue(0);
  const y = useSharedValue(0);
  const [range, setRange] = useState<Range>({ x0: 0, x1: 1, y0: 0, y1: 3 });
  useAnimatedReaction(
    () => ({
      x0: Math.floor(x.get() / tile),
      x1: Math.floor((x.get() + size.width) / tile),
      y0: Math.floor(y.get() / tile),
      y1: Math.floor((y.get() + size.height) / tile),
    }),
    (now, before) => {
      if (
        !before ||
        now.x0 !== before.x0 ||
        now.x1 !== before.x1 ||
        now.y0 !== before.y0 ||
        now.y1 !== before.y1
      )
        scheduleOnRN(setRange, now);
    },
  );
  const { scrollGrid, scroller } = useGridScroller(x, y);
  const alongX = useAnimatedStyle(() => ({ transform: [{ translateX: -x.get() }] }));
  const alongY = useAnimatedStyle(() => ({ transform: [{ translateY: -y.get() }] }));

  /** The place that was held, in this view, while its menu is up. */
  const [menu, setMenu] = useState<{ x: number; y: number }>();
  const press = (atX: number, atY: number, inX: number, inY: number) => {
    if (!onHold || atX >= width || atY >= height) return;
    void Haptics.selectionAsync();
    onHold(lineAt(rows, atY), lineAt(cols, atX));
    setMenu({ x: inX, y: inY });
  };
  const closeMenu = () => setMenu(undefined);
  const pick = (atX: number, atY: number) => {
    setMenu(undefined);
    if (atX < width && atY < height) onCell(lineAt(rows, atY), lineAt(cols, atX));
  };

  const place = picked && {
    x: cols[picked.col]!,
    y: rows[picked.row]!,
    endX: cols[picked.endCol + 1]!,
    endY: rows[picked.endRow + 1]!,
  };
  // Cells a filter has hidden have no room to mark.
  const box = place && place.endX > place.x && place.endY > place.y ? place : undefined;
  /** The corner that is held, 0 for none: 1 is the first cell's, 2 the last one's. */
  const held = useSharedValue(0);
  const finger = useSharedValue({ x: 0, y: 0 });
  /** Where the finger came down. A corner that is already near an edge doesn't scroll by itself. */
  const origin = useSharedValue({ x: 0, y: 0 });
  const still = useRef<{ row: number; col: number }>(undefined);
  const hold = (corner: number) => {
    setMenu(undefined);
    still.current =
      picked &&
      (corner === 1
        ? { row: picked.endRow, col: picked.endCol }
        : { row: picked.row, col: picked.col });
  };
  const stretch = (atX: number, atY: number) => {
    const from = still.current;
    if (!from || !onPick) return;
    const row = lineAt(rows, Math.max(0, atY));
    const col = lineAt(cols, Math.max(0, atX));
    const next = {
      row: Math.min(from.row, row),
      col: Math.min(from.col, col),
      endRow: Math.max(from.row, row),
      endCol: Math.max(from.col, col),
    };
    if (
      picked &&
      (next.row !== picked.row ||
        next.col !== picked.col ||
        next.endRow !== picked.endRow ||
        next.endCol !== picked.endCol)
    )
      onPick(next);
  };
  // Near an edge the sheet goes on under a finger that stays where it is.
  const follow = useFrameCallback(() => {
    if (!held.get()) return;
    const at = finger.get();
    const step = (place: number, from: number, room: number, before: number) =>
      place > room - edge && place > from + 9
        ? 7
        : place < before + edge && place < from - 9
          ? -7
          : 0;
    const dx = step(at.x, origin.get().x, size.width, stillX);
    const dy = step(at.y, origin.get().y, size.height, stillY);
    if (dx || dy)
      scrollGrid(
        Math.min(Math.max(0, width - size.width), Math.max(0, x.get() + dx)),
        Math.min(Math.max(0, height - size.height), Math.max(0, y.get() + dy)),
      );
    scheduleOnRN(
      stretch,
      at.x < stillX ? at.x : at.x + x.get(),
      at.y < stillY ? at.y : at.y + y.get(),
    );
  }, false);
  // On its own, so the gesture doesn't take the whole callback with it.
  const setFollowing = follow.setActive;
  const drag = Gesture.Pan()
    .enabled(Boolean(onPick && box))
    .manualActivation(true)
    .onTouchesDown((event, state) => {
      const touch = event.allTouches[0];
      if (!touch || !box || held.get()) return state.fail();
      const on = (atX: number, atY: number) =>
        Math.abs((atX < stillX ? atX : atX - x.get()) - touch.x) < near &&
        Math.abs((atY < stillY ? atY : atY - y.get()) - touch.y) < near;
      const corner = on(box.endX, box.endY) ? 2 : on(box.x, box.y) ? 1 : 0;
      if (!corner) return state.fail();
      held.set(corner);
      finger.set({ x: touch.x, y: touch.y });
      origin.set({ x: touch.x, y: touch.y });
      scheduleOnRN(hold, corner);
    })
    .onTouchesMove((event, state) => {
      const touch = event.allTouches[0];
      if (!touch) return;
      const at = finger.get();
      // A tap on a cell beside the corner stays a tap.
      if (Math.abs(touch.x - at.x) + Math.abs(touch.y - at.y) < 3) return;
      state.activate();
      finger.set({ x: touch.x, y: touch.y });
    })
    .onStart(() => {
      scheduleOnRN(setFollowing, true);
    })
    .onUpdate((event) => {
      finger.set({ x: event.x, y: event.y });
    })
    .onFinalize(() => {
      held.set(0);
      scheduleOnRN(setFollowing, false);
    });
  const tap = Gesture.Tap().onEnd((event) => {
    scheduleOnRN(
      pick,
      event.x < stillX ? event.x : event.x + x.get(),
      event.y < stillY ? event.y : event.y + y.get(),
    );
  });

  const longPress = Gesture.LongPress()
    .enabled(Boolean(onHold))
    .onStart((event) => {
      // A held corner is about to be dragged.
      if (held.get()) return;
      scheduleOnRN(
        press,
        event.x < stillX ? event.x : event.x + x.get(),
        event.y < stillY ? event.y : event.y + y.get(),
        event.x,
        event.y,
      );
    });

  const name = `${book.session}-${revision}-${sheet}-${zoom}`;
  const layer = ({ x0, x1, y0, y1 }: Range) => {
    const tiles = [];
    for (let row = Math.max(0, y0); row <= y1 && row * tile < height; row++)
      for (let col = Math.max(0, x0); col <= x1 && col * tile < width; col++)
        tiles.push(
          <Tile
            key={`${row}-${col}`}
            book={book}
            sheet={sheet}
            name={name}
            row={row}
            col={col}
            zoom={zoom}
            width={width}
            height={height}
          />,
        );
    return (
      <>
        {tiles}
        {box && picked ? (
          <View
            style={{
              left: box.x - 1,
              top: box.y - 1,
              width: box.endX - box.x + 2,
              height: box.endY - box.y + 2,
            }}
            className="absolute border-2 border-tone-blue"
          >
            {picked.row === picked.endRow && picked.col === picked.endCol ? null : (
              <View style={{ opacity: 0.12 }} className="flex-1 bg-tone-blue" />
            )}
            {onPick ? (
              <>
                <View
                  style={{ left: -6, top: -6 }}
                  className="absolute size-2.5 rounded-full bg-tone-blue"
                />
                <View
                  style={{ right: -6, bottom: -6 }}
                  className="absolute size-2.5 rounded-full bg-tone-blue"
                />
              </>
            ) : null}
          </View>
        ) : null}
      </>
    );
  };
  // One tile more than is seen on each side, so scrolling meets a drawn one.
  const around: Range = { x0: range.x0 - 1, x1: range.x1 + 1, y0: range.y0 - 1, y1: range.y1 + 1 };
  const endX = Math.floor(stillX / tile);
  const endY = Math.floor(stillY / tile);

  const lines = (starts: readonly number[], from: number, to: number, down: boolean) => {
    const marks = [];
    for (
      let line = lineAt(starts, Math.max(0, from));
      line < starts.length - 1 && starts[line]! < to;
      line++
    ) {
      const long = starts[line + 1]! - starts[line]!;
      if (long < 1) continue;
      const on =
        picked &&
        (down
          ? line >= picked.row && line <= picked.endRow
          : line >= picked.col && line <= picked.endCol);
      const last = down ? cols.length - 2 : rows.length - 2;
      marks.push(
        <Press
          key={line}
          scrolls
          disabled={!onPick}
          accessibilityLabel={down ? `Row ${line + 1}` : `Column ${columnName(line)}`}
          wash="bg-control-active"
          onPress={() =>
            onPick?.(
              down
                ? { row: line, endRow: line, col: 0, endCol: last }
                : { row: 0, endRow: last, col: line, endCol: line },
            )
          }
          style={
            down
              ? { top: starts[line], height: long, width: gutter }
              : { left: starts[line], width: long, height: head }
          }
          className={cn(
            "absolute items-center justify-center border-charcoal-border-strong",
            down ? "border-b-[0.5px]" : "border-r-[0.5px]",
            on && "bg-control-hover",
          )}
        >
          <Text
            allowFontScaling={false}
            oneLine
            tone={on ? "bright" : "muted"}
            style={{ fontSize: 12 * zoom, lineHeight: 16 * zoom }}
            className="tabular-nums"
          >
            {down ? line + 1 : columnName(line)}
          </Text>
        </Press>,
      );
    }
    return marks;
  };
  const clip = "absolute overflow-hidden bg-charcoal-bg";
  return (
    <View className="flex-1" accessibilityLabel="Sheet">
      <View
        style={{ height: head }}
        className="border-b-[0.5px] border-charcoal-border-strong bg-charcoal-bg"
      >
        {onPick ? (
          <Press
            accessibilityLabel="Whole sheet"
            wash="bg-control-active"
            style={{ width: gutter, height: head }}
            onPress={() =>
              onPick({ row: 0, col: 0, endRow: rows.length - 2, endCol: cols.length - 2 })
            }
          />
        ) : null}
        <View style={{ left: gutter, right: 0, height: head }} className={clip}>
          <Animated.View style={alongX}>
            {lines(cols, around.x0 * tile, (around.x1 + 1) * tile, false)}
          </Animated.View>
          {stillX ? (
            <View style={{ width: stillX, height: head }} className={clip}>
              {lines(cols, 0, stillX, false)}
            </View>
          ) : null}
        </View>
      </View>
      <View className="flex-1 flex-row">
        <View
          style={{ width: gutter }}
          className="overflow-hidden border-r-[0.5px] border-charcoal-border-strong bg-charcoal-bg"
        >
          <Animated.View style={alongY}>
            {lines(rows, around.y0 * tile, (around.y1 + 1) * tile, true)}
          </Animated.View>
          {stillY ? (
            <View style={{ width: gutter, height: stillY }} className={clip}>
              {lines(rows, 0, stillY, true)}
            </View>
          ) : null}
        </View>
        <GestureDetector gesture={Gesture.Simultaneous(Gesture.Exclusive(longPress, tap), drag)}>
          <View
            className="flex-1 overflow-hidden"
            onLayout={(event) =>
              setSize({
                width: event.nativeEvent.layout.width,
                height: event.nativeEvent.layout.height,
              })
            }
          >
            <GridScroller scroller={scroller} width={width} height={height} onDrag={closeMenu}>
              <View style={{ width, height, backgroundColor: paper }} className="overflow-hidden">
                {layer(around)}
              </View>
            </GridScroller>
            {stillY ? (
              <View
                pointerEvents="none"
                style={{ left: 0, right: 0, top: 0, height: stillY }}
                className={clip}
              >
                <Animated.View style={[{ width, height, backgroundColor: paper }, alongX]}>
                  {layer({ ...around, y0: 0, y1: endY })}
                </Animated.View>
              </View>
            ) : null}
            {stillX ? (
              <View
                pointerEvents="none"
                style={{ left: 0, top: 0, bottom: 0, width: stillX }}
                className={clip}
              >
                <Animated.View style={[{ width, height, backgroundColor: paper }, alongY]}>
                  {layer({ ...around, x0: 0, x1: endX })}
                </Animated.View>
              </View>
            ) : null}
            {stillX && stillY ? (
              <View
                pointerEvents="none"
                style={{ left: 0, top: 0, width: stillX, height: stillY }}
                className={clip}
              >
                <View style={{ width, height, backgroundColor: paper }}>
                  {layer({ x0: 0, x1: endX, y0: 0, y1: endY })}
                </View>
              </View>
            ) : null}
            {stillX ? (
              <View
                pointerEvents="none"
                style={{ left: stillX - 1, height: Math.min(size.height, height) }}
                className="absolute top-0 w-px bg-cream-muted"
              />
            ) : null}
            {stillY ? (
              <View
                pointerEvents="none"
                style={{ top: stillY - 1, width: Math.min(size.width, width) }}
                className="absolute left-0 h-px bg-cream-muted"
              />
            ) : null}
          </View>
        </GestureDetector>
        {menu && actions ? (
          <View
            pointerEvents="box-none"
            style={{ left: gutter }}
            className="absolute inset-y-0 right-0"
          >
            <SelectionMenu
              at={{ x: menu.x, top: menu.y - 18, bottom: menu.y }}
              across={size.width}
              actions={actions.map((action) => ({
                ...action,
                onPress: () => (closeMenu(), action.onPress()),
              }))}
            />
          </View>
        ) : null}
      </View>
    </View>
  );
}

type TileProps = {
  book: OfficeFile<"sheets">;
  sheet: number;
  name: string;
  row: number;
  col: number;
  zoom: number;
  width: number;
  height: number;
};

function Tile({ book, sheet, name, row, col, zoom, width, height }: TileProps) {
  const [uri, setUri] = useState<string>();
  // The last tiles stop where the sheet does.
  const wide = Math.min(side, Math.ceil(width / zoom) - col * side);
  const tall = Math.min(side, Math.ceil(height / zoom) - row * side);
  useEffect(() => {
    let wanted = true;
    const picture = pictureFile(`${name}-${row}-${col}`);
    const area = { x: col * side, y: row * side, width: wide, height: tall };
    const drawn = picture.exists
      ? Promise.resolve()
      : drawSheet(book, sheet, area, Math.min(4, zoom * PixelRatio.get()), picture.uri);
    drawn.then(() => wanted && setUri(picture.uri)).catch(() => undefined);
    return () => {
      wanted = false;
    };
  }, [book, col, name, row, sheet, tall, wide, zoom]);
  const place = {
    position: "absolute",
    left: col * side * zoom,
    top: row * side * zoom,
    width: wide * zoom,
    height: tall * zoom,
  } as const;
  return uri ? <Image source={uri} style={place} contentFit="fill" /> : null;
}
