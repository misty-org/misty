import type { ReactElement, Ref } from "react";
import { FlatList, type FlatListProps } from "react-native";

/** How far a page is scrolled, in points of the screen, and zoomed. */
export type Zoomed = { x: number; y: number; zoom: number };
/** Offsets are in points of the screen too, however far it is zoomed. */
export type ZoomHandle = {
  scrollToOffset: (to: { offset: number; animated?: boolean }) => void;
  scrollToIndex: (to: { index: number; viewPosition?: number; animated?: boolean }) => void;
};
export type ZoomListProps<Item> = Omit<FlatListProps<Item>, "onScroll" | "onScrollEndDrag" | "onMomentumScrollEnd" | "CellRendererComponent" | "ListFooterComponent"> & {
  ref?: Ref<ZoomHandle>;
  ListFooterComponent?: ReactElement;
  /** How far two fingers can zoom in. */
  most: number;
  onMove?: (to: Zoomed) => void;
  /** Told once the fingers have let go. */
  onSettle?: (zoom: number) => void;
};

/** A list that two fingers zoom, by the scroll view's own zoom. */
export function ZoomList<Item>({ ref, most, onMove, onSettle, ...props }: ZoomListProps<Item>) {
  return (
    <FlatList
      {...props}
      ref={ref as Ref<FlatList<Item>>}
      minimumZoomScale={1}
      maximumZoomScale={most}
      onScroll={({ nativeEvent: { contentOffset, zoomScale } }) => onMove?.({ ...contentOffset, zoom: zoomScale || 1 })}
      onScrollEndDrag={({ nativeEvent }) => onSettle?.(nativeEvent.zoomScale ?? 1)}
      onMomentumScrollEnd={({ nativeEvent }) => onSettle?.(nativeEvent.zoomScale ?? 1)}
    />
  );
}
