import { Text } from "@misty/ui-native";
import { Image } from "expo-image";
import { useEffect, useMemo, useRef, useState, type ReactNode, type Ref } from "react";
import { FlatList, PixelRatio, Pressable, View, useWindowDimensions, type FlatList as FlatListInstance, type GestureResponderEvent } from "react-native";
import { dropFile, pictureFile } from "./contents";

/** Paper is white in any theme: it is the file's color, not the app's. */
export const paper = "#ffffff";

export type Page = { width: number; height: number; note?: string; hidden?: boolean };
export type DrawPage = (index: number, width: number, to: string) => Promise<unknown>;

/** The most pixels one page is drawn with, which keeps a zoomed page from filling the phone's memory. */
const most = 14_000_000;

/** One page's picture. It keeps the last one until a sharper or newer one is drawn. */
export function PagePicture({
  name,
  index,
  width,
  ratio,
  draw,
}: {
  name: string;
  index: number;
  width: number;
  /** The page's width for its height. */
  ratio: number;
  draw: DrawPage;
}) {
  const [shown, setShown] = useState<{ uri: string; ratio: number }>();
  const file = `${name}-${index}-${width}`;
  // One at a time and in order. While someone types, the ones a newer edit has overtaken are skipped.
  const line = useRef(Promise.resolve());
  const last = useRef<{ name: string; uri: string }>(undefined);
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);
  useEffect(() => {
    let wanted = true;
    const show = async () => {
      if (!wanted) return;
      const picture = pictureFile(file);
      if (!picture.exists) await draw(index, width, picture.uri);
      if (!here.current) return;
      setShown({ uri: picture.uri, ratio });
      const before = last.current;
      last.current = { name, uri: picture.uri };
      // What an edit replaced is never shown again.
      if (before && before.name !== name) setTimeout(() => dropFile(before.uri), 1000);
    };
    line.current = line.current.then(show).catch(() => undefined);
    return () => {
      wanted = false;
    };
  }, [draw, file, index, name, ratio, width]);
  // Shrunk to the view's own size, a page drawn for zooming would be soft again.
  // An edit can make the page longer, and its last picture must not stretch to fit.
  return shown ? (
    <Image source={shown.uri} allowDownscaling={false} style={{ width: "100%", aspectRatio: shown.ratio }} contentFit="fill" />
  ) : null;
}

/** What of the pages is on screen: how far they are scrolled and zoomed, and the room they have. */
export type PageView = { x: number; y: number; zoom: number; width: number; height: number };

/** A file's pages down the screen, zoomed with two fingers. A page is drawn again when it is zoomed, so it stays sharp. */
export function PageList({
  ref,
  pages,
  name,
  draw,
  label,
  gap = 0,
  room,
  top = gap,
  over,
  still,
  onTap,
  onHold,
  onBelow,
  onPage,
  onView,
  onRest,
}: {
  ref?: Ref<FlatListInstance>;
  pages: readonly Page[];
  /** Says which contents a page has. A new name draws it again. */
  name: string | ((index: number) => string);
  draw: DrawPage;
  /** What a page is called: "Page" or "Slide". */
  label: string;
  /** The space around each page. Without it they join into one. */
  gap?: number;
  /** The space over the first page, and under the last. */
  top?: number;
  room: number;
  /** What lies over a page, such as a table that scrolls sideways. `pixels` is the width it is drawn with. */
  over?: (index: number, across: number, pixels: number) => ReactNode;
  /** Where a page was tapped, as parts of its width and height. */
  onTap?: (index: number, x: number, y: number) => void;
  onHold?: (index: number, x: number, y: number) => void;
  /** The empty room under the last page was tapped, this far across it. */
  onBelow?: (x: number) => void;
  /** Doesn't scroll, while something on a page is dragged. */
  still?: boolean;
  onPage?: (index: number) => void;
  onView?: (view: PageView) => void;
  /** Told once the pages have come to rest, and with nothing when they move again. */
  onRest?: (view?: PageView) => void;
}) {
  const { width: screen } = useWindowDimensions();
  const [sharp, setSharp] = useState(1);
  const across = screen - gap * 2;
  const heights = useMemo(() => pages.map((page) => (across * page.height) / Math.max(page.width, 1)), [across, pages]);
  /** How tall each page is with the words under it, once it has been laid out. */
  const measured = useRef<number[]>([]);
  const view = useRef<PageView>({ x: 0, y: 0, zoom: 1, width: screen, height: 0 });
  const resting = useRef<ReturnType<typeof setTimeout>>(undefined);
  const moved = (now: Partial<PageView>) => {
    view.current = { ...view.current, ...now };
    onView?.(view.current);
    if (!onRest) return;
    if (resting.current === undefined) onRest(undefined);
    clearTimeout(resting.current);
    resting.current = setTimeout(() => {
      resting.current = undefined;
      onRest(view.current);
    }, 90);
  };
  useEffect(() => () => clearTimeout(resting.current), []);
  const settle = (zoom: number | undefined) => setSharp(Math.min(3, Math.max(1, Math.ceil((zoom ?? 1) - 0.15))));
  return (
    <FlatList
      ref={ref}
      data={pages}
      keyExtractor={(_, index) => String(index)}
      className="flex-1"
      style={gap ? undefined : { backgroundColor: paper }}
      contentContainerStyle={{ paddingTop: top, paddingBottom: onBelow ? 0 : room, flexGrow: 1 }}
      ListFooterComponentStyle={{ flexGrow: 1 }}
      ListFooterComponent={
        onBelow ? (
          <Pressable accessible={false} onPress={({ nativeEvent }) => onBelow(nativeEvent.locationX / screen)} style={{ flexGrow: 1, minHeight: room }} />
        ) : undefined
      }
      minimumZoomScale={1}
      maximumZoomScale={4}
      initialNumToRender={2}
      maxToRenderPerBatch={2}
      windowSize={3}
      scrollEventThrottle={onRest ? 16 : 32}
      scrollEnabled={!still}
      keyboardShouldPersistTaps="handled"
      onLayout={(event) => moved({ width: event.nativeEvent.layout.width, height: event.nativeEvent.layout.height })}
      onScroll={(event) => {
        const { contentOffset, layoutMeasurement, zoomScale } = event.nativeEvent;
        moved({ x: contentOffset.x, y: contentOffset.y, zoom: zoomScale || 1 });
        const middle = (contentOffset.y + layoutMeasurement.height / 2) / (zoomScale || 1);
        let end = top;
        const at = heights.findIndex((height, index) => (end += (measured.current[index] ?? height) + gap) > middle);
        onPage?.(at < 0 ? pages.length - 1 : at);
      }}
      onScrollToIndexFailed={() => undefined}
      onScrollEndDrag={(event) => settle(event.nativeEvent.zoomScale)}
      onMomentumScrollEnd={(event) => settle(event.nativeEvent.zoomScale)}
      renderItem={({ item, index }) => {
        const height = heights[index]!;
        const at = ({ nativeEvent }: GestureResponderEvent) => [index, nativeEvent.locationX / across, nativeEvent.locationY / height] as const;
        const pixels = Math.round(Math.min(across * PixelRatio.get() * sharp, Math.sqrt((most * across) / height)));
        return (
          <View style={{ marginHorizontal: gap, marginBottom: gap }} onLayout={(event) => (measured.current[index] = event.nativeEvent.layout.height)}>
            <Pressable
              accessibilityRole={onTap ? "button" : "image"}
              accessibilityLabel={`${label} ${index + 1} of ${pages.length}${item.hidden ? ", hidden" : ""}`}
              onPress={(event) => onTap?.(...at(event))}
              onLongPress={onHold && ((event) => onHold(...at(event)))}
              style={{ width: across, height, backgroundColor: paper, borderRadius: gap ? 5 : 0, opacity: item.hidden ? 0.45 : 1 }}
              className="overflow-hidden"
            >
              <PagePicture name={typeof name === "string" ? name : name(index)} index={index} width={pixels} ratio={item.width / item.height} draw={draw} />
            </Pressable>
            {over?.(index, across, pixels)}
            {item.note || item.hidden ? (
              <Text size="meta" tone="muted" className="px-1 pt-2 pb-3">
                {[item.hidden ? "Hidden slide." : "", item.note].filter(Boolean).join(" ")}
              </Text>
            ) : null}
          </View>
        );
      }}
    />
  );
}
