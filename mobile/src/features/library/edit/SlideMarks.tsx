import { Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import type { SlideShape, SlideWords } from "../../../../modules/office";
import { Caret } from "./DocMarks";
import { DragSpot } from "./DragSpot";
import type { Scene } from "./slideWriter";

export type Box = { x: number; y: number; width: number; height: number };
type Point = { x: number; y: number };

const turned = ({ x, y }: Point, degrees: number) => {
  const angle = (degrees * Math.PI) / 180;
  return {
    x: x * Math.cos(angle) - y * Math.sin(angle),
    y: x * Math.sin(angle) + y * Math.cos(angle),
  };
};

/** Where a point is in a shape, as parts of its width and height, however it is turned. */
export function within(shape: Box & { rotation: number }, at: Point, slop = 0) {
  const middle = { x: shape.x + shape.width / 2, y: shape.y + shape.height / 2 };
  const flat = turned({ x: at.x - middle.x, y: at.y - middle.y }, -shape.rotation);
  if (Math.abs(flat.x) > shape.width / 2 + slop || Math.abs(flat.y) > shape.height / 2 + slop)
    return undefined;
  return {
    x: shape.width ? flat.x / shape.width + 0.5 : 0,
    y: shape.height ? flat.y / shape.height + 0.5 : 0,
  };
}

const corners = [
  { name: "Top left corner", x: -1, y: -1 },
  { name: "Top right corner", x: 1, y: -1 },
  { name: "Bottom left corner", x: -1, y: 1 },
  { name: "Bottom right corner", x: 1, y: 1 },
] as const;

/** A corner pulled by a finger. The corner across from it stays where it is. */
function pulled(shape: SlideShape, corner: Point, by: Point, least: number): Box {
  const flat = turned(by, -shape.rotation);
  const line = shape.width < least || shape.height < least;
  let width = Math.max(line ? 0 : least, shape.width + flat.x * corner.x);
  let height = Math.max(line ? 0 : least, shape.height + flat.y * corner.y);
  if (shape.keepAspect && !line) {
    const grown = Math.max(width / shape.width, height / shape.height);
    width = shape.width * grown;
    height = shape.height * grown;
  }
  const shift = turned(
    { x: ((width - shape.width) * corner.x) / 2, y: ((height - shape.height) * corner.y) / 2 },
    shape.rotation,
  );
  return {
    x: shape.x + shape.width / 2 + shift.x - width / 2,
    y: shape.y + shape.height / 2 + shift.y - height / 2,
    width,
    height,
  };
}

/** The frame around the chosen shape. A finger moves it, and its corners size it. */
function ShapeFrame({
  shape,
  scale,
  zoom,
  onHeld,
  onPlace,
  onTap,
}: {
  shape: SlideShape;
  scale: number;
  zoom: number;
  onHeld: (on: boolean) => void;
  onPlace: (box: Box) => Promise<unknown>;
  onTap: (at: Point) => void;
}) {
  const [live, setLive] = useState<Box>();
  const box = live ?? shape;
  const place = (next: Box) => {
    setLive(next);
    void onPlace(next).then(() => setLive(undefined));
  };
  /** A finger's way over the screen, in the slide's own measure. */
  const way = ({ x, y }: Point) => ({ x: x / zoom / scale, y: y / zoom / scale });
  const moved = (by: Point): Box => ({
    x: shape.x + way(by).x,
    y: shape.y + way(by).y,
    width: shape.width,
    height: shape.height,
  });
  const knob = 10 / zoom;
  const touch = 45 / zoom;
  const width = box.width * scale;
  const height = box.height * scale;
  // A line is thinner than a finger, so what answers around it is not.
  const spareX = Math.max(0, touch - width) / 2;
  const spareY = Math.max(0, touch - height) / 2;
  return (
    <View
      pointerEvents="box-none"
      style={{
        position: "absolute",
        left: box.x * scale,
        top: box.y * scale,
        width,
        height,
        transform: [{ rotate: `${shape.rotation}deg` }],
      }}
    >
      <View
        pointerEvents="none"
        style={{ left: -1, right: -1, top: -1, bottom: -1, borderWidth: 2 / zoom }}
        className="absolute border-tone-blue"
      />
      <DragSpot
        label={
          { shape: "Shape", picture: "Picture", table: "Table", chart: "Chart", group: "Group" }[
            shape.kind
          ]
        }
        style={{ left: -spareX, right: -spareX, top: -spareY, bottom: -spareY }}
        onHeld={onHeld}
        onMove={shape.canMove ? (by) => setLive(moved(by)) : undefined}
        onDrop={shape.canMove ? (by) => place(moved(by)) : undefined}
        onTap={({ x, y }) => {
          const middle = turned(
            {
              x: (x - spareX) / scale - shape.width / 2,
              y: (y - spareY) / scale - shape.height / 2,
            },
            shape.rotation,
          );
          onTap({
            x: shape.x + shape.width / 2 + middle.x,
            y: shape.y + shape.height / 2 + middle.y,
          });
        }}
      />
      {shape.canResize
        ? corners.map((corner) => (
            <DragSpot
              key={corner.name}
              label={corner.name}
              style={{
                left: (width * (corner.x + 1)) / 2 - touch / 2,
                top: (height * (corner.y + 1)) / 2 - touch / 2,
                width: touch,
                height: touch,
                alignItems: "center",
                justifyContent: "center",
              }}
              onHeld={onHeld}
              onMove={(by) => setLive(pulled(shape, corner, way(by), 18 / scale))}
              onDrop={(by) => place(pulled(shape, corner, way(by), 18 / scale))}
            >
              <View
                pointerEvents="none"
                style={{ width: knob, height: knob }}
                className="rounded-full bg-tone-blue"
              />
            </DragSpot>
          ))
        : null}
    </View>
  );
}

/** The caret, or what is selected with a grip at each end. */
function WordMarks({
  words,
  scale,
  zoom,
  onHeld,
  onEnd,
}: {
  words: SlideWords;
  scale: number;
  zoom: number;
  onHeld: (on: boolean) => void;
  onEnd: (end: "start" | "end", to: Point) => unknown;
}) {
  const [held, setHeld] = useState<{ end: "start" | "end"; from: Point }>();
  const lines = [];
  for (let at = 0; at + 7 < words.selected.length; at += 8) {
    const [x1, y1, x2, y2, x3, y3, x4, y4] = words.selected.slice(at, at + 8) as [
      number,
      number,
      number,
      number,
      number,
      number,
      number,
      number,
    ];
    // The shape may be turned, and its words with it.
    lines.push({
      start: { x: (x1 + x4) / 2, y: (y1 + y4) / 2 },
      end: { x: (x2 + x3) / 2, y: (y2 + y3) / 2 },
      width: Math.hypot(x2 - x1, y2 - y1),
      height: Math.hypot(x4 - x1, y4 - y1),
      rotate: `${(Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI}deg`,
    });
  }
  const first = lines[0];
  const last = lines[lines.length - 1];
  if (!first || !last) {
    if (!words.caret) return null;
    const [x1, y1, x2, y2] = words.caret;
    const height = Math.hypot(x2 - x1, y2 - y1) * scale;
    const angle = (Math.atan2(x1 - x2, y2 - y1) * 180) / Math.PI;
    return (
      <Caret
        x={((x1 + x2) / 2) * scale}
        y={((y1 + y2) / 2) * scale - height / 2}
        height={height}
        angle={angle}
      />
    );
  }
  const knob = 10 / zoom;
  const touch = 45 / zoom;
  const ends = [
    { end: "start" as const, middle: first.start, line: first },
    { end: "end" as const, middle: last.end, line: last },
  ];
  // On a short word the two would answer over each other, so each keeps to its own side.
  const apart = {
    x: Math.abs(last.end.x - first.start.x) * scale,
    y: Math.abs(last.end.y - first.start.y) * scale,
  };
  const aside = apart.y < touch ? Math.max(0, touch - apart.x) / 2 : 0;
  return (
    <>
      {lines.map(({ start, end, rotate, ...line }, index) => {
        const width = Math.max(3, line.width * scale);
        const height = line.height * scale;
        return (
          <View
            key={index}
            pointerEvents="none"
            style={{
              left: ((start.x + end.x) / 2) * scale - width / 2,
              top: ((start.y + end.y) / 2) * scale - height / 2,
              width,
              height,
              opacity: 0.22,
              transform: [{ rotate }],
            }}
            className="absolute bg-tone-blue"
          />
        );
      })}
      {ends.map(({ end, middle, line }) => {
        const tall = line.height * scale;
        const side = end === "start" ? -aside : aside;
        return (
          <DragSpot
            key={end}
            label={end === "start" ? "Start of the selection" : "End of the selection"}
            style={{
              left: middle.x * scale - touch / 2 + side,
              top: middle.y * scale - touch / 2,
              width: touch,
              height: touch,
              alignItems: "center",
              justifyContent: "center",
            }}
            onHeld={(on) => {
              onHeld(on);
              setHeld(on ? { end, from: middle } : undefined);
            }}
            onMove={(by) => {
              const from = held?.end === end ? held.from : middle;
              return onEnd(end, {
                x: from.x + by.x / zoom / scale,
                y: from.y + by.y / zoom / scale,
              });
            }}
          >
            <View
              pointerEvents="none"
              style={{
                left: -side,
                width: knob,
                height: tall,
                transform: [{ rotate: line.rotate }],
              }}
              className="items-center"
            >
              <View style={{ width: 2 / zoom, height: tall }} className="bg-tone-blue" />
              <View
                style={{ width: knob, height: knob, top: end === "start" ? 1 - knob : tall - 1 }}
                className="absolute rounded-full bg-tone-blue"
              />
            </View>
          </DragSpot>
        );
      })}
    </>
  );
}

/** What is chosen on a slide, drawn over it. */
export function SlideMarks({
  scene,
  scale,
  zoom,
  onHeld,
  onPlace,
  onTap,
  onEnd,
}: {
  scene: Scene;
  /** Points to the slide's own measure. */
  scale: number;
  zoom: number;
  onHeld: (on: boolean) => void;
  onPlace: (box: Box) => Promise<unknown>;
  onTap: (at: Point) => void;
  onEnd: (end: "start" | "end", to: Point) => unknown;
}) {
  const { parts, shape, words, cell } = scene;
  const table = shape?.table;
  /** Whether something else lies where an empty place would say what it is for. */
  const covered = (place: Box) =>
    parts.shapes.some(
      (item) =>
        !(item.placeholder && item.length === 0) &&
        within(item, { x: place.x + place.width / 2, y: place.y + place.height / 2 }),
    );
  return (
    <View pointerEvents="box-none" className="absolute inset-0">
      {parts.shapes.map((item) =>
        // An empty place in a layout draws nothing, so its edge shows where it is.
        item.placeholder && item.length === 0 && item !== shape ? (
          <View
            key={item.node}
            pointerEvents="none"
            style={{
              left: item.x * scale,
              top: item.y * scale,
              width: item.width * scale,
              height: item.height * scale,
            }}
            className="absolute items-center justify-center overflow-hidden rounded-sm border border-dashed border-tone-blue"
          >
            {covered(item) ? null : (
              <Text size="micro" className="text-tone-blue">
                Tap to write
              </Text>
            )}
          </View>
        ) : null,
      )}
      {shape && words ? (
        <>
          <View
            pointerEvents="none"
            style={{
              left: shape.x * scale,
              top: shape.y * scale,
              width: shape.width * scale,
              height: shape.height * scale,
              transform: [{ rotate: `${shape.rotation}deg` }],
              borderWidth: 1 / zoom,
            }}
            className="absolute border-tone-blue"
          />
          <WordMarks words={words} scale={scale} zoom={zoom} onHeld={onHeld} onEnd={onEnd} />
        </>
      ) : shape ? (
        <ShapeFrame
          key={shape.node}
          shape={shape}
          scale={scale}
          zoom={zoom}
          onHeld={onHeld}
          onPlace={onPlace}
          onTap={onTap}
        />
      ) : null}
      {shape && table && cell ? (
        <View
          pointerEvents="none"
          style={{
            left: (shape.x + shape.width * table.cols[cell.col]!) * scale,
            top: (shape.y + shape.height * table.rows[cell.row]!) * scale,
            width: shape.width * (table.cols[cell.col + 1]! - table.cols[cell.col]!) * scale,
            height: shape.height * (table.rows[cell.row + 1]! - table.rows[cell.row]!) * scale,
          }}
          className="absolute"
        >
          <View style={{ opacity: 0.18 }} className="flex-1 bg-tone-blue" />
        </View>
      ) : null}
    </View>
  );
}
