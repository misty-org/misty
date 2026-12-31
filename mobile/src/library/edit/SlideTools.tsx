import {
  afterSheet,
  ActionSheet,
  BottomSheet,
  Button,
  ChoiceGroup,
  EditBar,
  EditBarGap,
  IconButton,
  OptionRow,
  Stepper,
  SwatchRow,
  Text,
  TextField,
  type ActionRow,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import {
  ALargeSmall,
  ArrowUpRight,
  Bold,
  ChartColumn,
  Circle,
  ClipboardPaste,
  Copy,
  CopyPlus,
  Ellipsis,
  Image,
  IndentDecrease,
  IndentIncrease,
  Italic,
  Layers,
  LayoutTemplate,
  List,
  ListOrdered,
  Minus,
  NotebookPen,
  PaintBucket,
  Plus,
  RectangleHorizontal,
  Rows3,
  Square,
  Strikethrough,
  Table2,
  TextSelect,
  Trash2,
  Type,
  Underline,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { fills, inks } from "./colors";
import { pickPicture } from "./pictures";
import { wordAt, type Scene, type SlideWriter } from "./slideWriter";

type Step =
  "insert" | "layout" | "notes" | "slide" | "text" | "look" | "order" | "table" | "newTable";

const colorOf = (hex?: string) => (hex ? `srgb ${hex.slice(1).toUpperCase()}` : "none");
/** Fill and line aren't told by the engine, so no swatch is marked until one is picked. */
const unknown = "unknown";
/** EMU to a point. */
const point = 12_700;

/** What can be done to a slide, a shape on it or the words in one, in the bar at the foot of the page. */
export function SlideTools({
  writer,
  scene,
  onSheet,
  onSlide,
}: {
  writer: SlideWriter;
  scene: Scene;
  onSheet: (open: boolean) => void;
  onSlide: (index: number) => void;
}) {
  const { act, info, problem } = writer;
  const { at, parts, shape, words, format, cell } = scene;
  const [step, setStep] = useState<Step>();
  const [notes, setNotes] = useState("");
  const [size, setSize] = useState({ rows: 3, cols: 3 });
  const [picked, setPicked] = useState<{ node?: number; fill?: string; line?: string }>({});
  const now = picked.node === shape?.node ? picked : {};
  const open = (next: Step) => {
    setStep(next);
    onSheet(true);
  };
  const close = () => {
    setStep(undefined);
    onSheet(false);
  };
  const { width, height } = info;
  const node = shape?.node;
  const same = () => ({ at, node, range: words && { start: words.start, end: words.end }, cell });

  // ── The slide ──
  /** A place in the middle of the slide, as parts of its size. */
  const middle = (wide: number, tall: number) => ({
    x: Math.round((width * (1 - wide)) / 2),
    y: Math.round((height * (1 - tall)) / 2),
    cx: Math.round(width * wide),
    cy: Math.round(height * tall),
  });
  const insert = (action: string, payload: Record<string, unknown>, write = false) =>
    void act(action, payload, ({ node: made }) => ({
      at,
      node: made as number,
      range: write ? { start: 0, end: 0 } : undefined,
    }));
  const addPicture = async () => {
    const chosen = await pickPicture();
    if (!chosen) return;
    const fit = Math.min((width * 0.6) / chosen.width, (height * 0.6) / chosen.height);
    insert("insert_picture", {
      picture: chosen.picture,
      ...middle((chosen.width * fit) / width, (chosen.height * fit) / height),
    });
  };
  /** `gone` is the slide that takes the place of a deleted one. */
  const turnTo = (action: string, payload?: Record<string, unknown>, gone?: number) =>
    void act(
      action,
      payload,
      (extra) => ({ at: (gone ?? extra.slide ?? extra.activeSlide ?? at) as number }),
      true,
    ).then((next) => next && onSlide(next.at));
  const slide = info.slides[at];
  const slideRows: ActionRow[] = [
    { label: "Duplicate slide", onPress: () => turnTo("duplicate_slide") },
    ...(at > 0
      ? [{ label: "Move up", onPress: () => turnTo("move_slide", { from: at, to: at - 1 }) }]
      : []),
    ...(at < info.slides.length - 1
      ? [{ label: "Move down", onPress: () => turnTo("move_slide", { from: at, to: at + 1 }) }]
      : []),
    {
      label: slide?.hidden ? "Show in the slideshow" : "Hide from the slideshow",
      onPress: () => void act("set_slide_hidden", { hidden: !slide?.hidden }),
    },
    ...(info.slides.length > 1
      ? [
          {
            label: "Delete slide",
            danger: true,
            onPress: () => turnTo("delete_slide", undefined, Math.min(at, info.slides.length - 2)),
          },
        ]
      : []),
  ];

  // ── The words ──
  const all = words ? [...words.text] : [];
  /** What a change of letters is for: what is selected, the word the caret is in, or everything in the shape. */
  const letters = () => {
    if (!words) return { start: 0, end: shape?.length ?? 0 };
    if (words.start !== words.end) return { start: words.start, end: words.end };
    const word = wordAt(words.text, words.end);
    return word.start === word.end ? { start: 0, end: all.length } : word;
  };
  const place = words
    ? { start: words.start, end: words.end }
    : { start: 0, end: shape?.length ?? 0 };
  const text = (action: string, payload: Record<string, unknown>) =>
    void act(action, { part: shape?.part, node, ...letters(), ...payload }, same);
  const paragraphs = (what: number, value: string) =>
    void act("text_set_paragraphs", { part: shape?.part, node, ...place, what, value }, same);
  const toggle = (name: "bold" | "italic" | "underline" | "strike", code: number) => ({
    active: format?.[name],
    onPress: () => text("text_toggle", { toggle: code }),
  });
  const written = all.slice(words?.start, words?.end).join("").replace(/\v/g, "\n");
  const paste = async () => {
    const put = (await Clipboard.getStringAsync()).replace(/\r\n?/g, "\n");
    if (!put || !words) return;
    const end = words.start + [...put].length;
    await act(
      "text_insert",
      { part: shape?.part, node, start: words.start, end: words.end, text: put, typing: false },
      () => ({ at, node, range: { start: end, end } }),
    );
  };

  // ── The shape ──
  const table = shape?.table;
  const tableRows: ActionRow[] =
    table && cell
      ? (
          [
            ["Add a row above", 0, cell.row],
            ["Add a row below", 0, cell.row + 1],
            ["Add a column to the left", 2, cell.col],
            ["Add a column to the right", 2, cell.col + 1],
            ...(table.rows.length > 2 ? [["Delete row", 1, cell.row] as const] : []),
            ...(table.cols.length > 2 ? [["Delete column", 3, cell.col] as const] : []),
          ] as const
        ).map(([label, what, where]) => ({
          label,
          danger: label.startsWith("Delete"),
          onPress: () => void act("edit_table", { node, what, at: where }, same),
        }))
      : [];
  const turn = (rotation: number) =>
    shape &&
    void act(
      "set_transform",
      {
        node,
        x: shape.x,
        y: shape.y,
        cx: shape.width,
        cy: shape.height,
        rotation: Math.round((((rotation % 360) + 360) % 360) * 60_000),
      },
      same,
    );

  const footer = (
    <Button size="lg" variant="secondary" label="Done" onPress={close} className="mx-3 mt-2" />
  );
  return (
    <View className="border-t-[0.5px] border-charcoal-border pt-1">
      {problem ? (
        <Text size="meta" tone="danger" className="px-4 pt-1">
          {problem}
        </Text>
      ) : null}
      <EditBar label={words ? "Words" : shape ? "Shape" : "Slide"}>
        {shape ? (
          <>
            {format && (words || shape.length) ? (
              <>
                <IconButton
                  label="Text size, alignment and color"
                  icon={ALargeSmall}
                  onPress={() => open("text")}
                />
                <IconButton label="Bold" icon={Bold} {...toggle("bold", 0)} />
                <IconButton label="Italic" icon={Italic} {...toggle("italic", 1)} />
                <IconButton label="Underline" icon={Underline} {...toggle("underline", 2)} />
                <IconButton label="Strikethrough" icon={Strikethrough} {...toggle("strike", 3)} />
                <EditBarGap />
                <IconButton
                  label="Bullets"
                  icon={List}
                  active={format.list === "bullet"}
                  onPress={() => paragraphs(1, "toggle")}
                />
                <IconButton
                  label="Numbers"
                  icon={ListOrdered}
                  active={format.list === "numbered"}
                  onPress={() => paragraphs(2, "toggle")}
                />
                {words ? (
                  <>
                    <IconButton
                      label="Less indent"
                      icon={IndentDecrease}
                      onPress={() => paragraphs(3, "down")}
                    />
                    <IconButton
                      label="More indent"
                      icon={IndentIncrease}
                      onPress={() => paragraphs(3, "up")}
                    />
                  </>
                ) : null}
                <EditBarGap />
              </>
            ) : null}
            {words ? (
              <>
                <IconButton
                  label="Select all"
                  icon={TextSelect}
                  onPress={() =>
                    void writer.choose({ at, node, range: { start: 0, end: all.length } })
                  }
                />
                {written ? (
                  <IconButton
                    label="Copy"
                    icon={Copy}
                    onPress={() => void Clipboard.setStringAsync(written)}
                  />
                ) : null}
                <IconButton label="Paste" icon={ClipboardPaste} onPress={() => void paste()} />
              </>
            ) : (
              <>
                {table && cell ? (
                  <IconButton label="Rows and columns" icon={Rows3} onPress={() => open("table")} />
                ) : null}
                {shape.kind === "shape" ? (
                  <IconButton
                    label="Fill and line"
                    icon={PaintBucket}
                    onPress={() => open("look")}
                  />
                ) : null}
                <IconButton
                  label="Order and rotation"
                  icon={Layers}
                  onPress={() => open("order")}
                />
                <IconButton
                  label="Duplicate"
                  icon={CopyPlus}
                  onPress={() =>
                    void act("duplicate_shapes", { nodes: [node] }, ({ nodes }) => ({
                      at,
                      node: (nodes as number[])[0],
                    }))
                  }
                />
                <IconButton
                  label="Delete"
                  icon={Trash2}
                  onPress={() => void act("delete_shapes", { nodes: [node] }, () => ({ at }))}
                />
              </>
            )}
          </>
        ) : (
          <>
            <Button label="Insert" icon={Plus} onPress={() => open("insert")} />
            <Button
              label="New slide"
              icon={RectangleHorizontal}
              onPress={() => turnTo("new_slide", { at: at + 1 })}
            />
            <IconButton label="Layout" icon={LayoutTemplate} onPress={() => open("layout")} />
            <IconButton
              label="Notes"
              icon={NotebookPen}
              active={Boolean(slide?.notes)}
              onPress={() => {
                setNotes(slide?.notes ?? "");
                open("notes");
              }}
            />
            <IconButton label="Slide" icon={Ellipsis} onPress={() => open("slide")} />
          </>
        )}
      </EditBar>
      <ActionSheet
        open={step === "insert"}
        onClose={close}
        label="Insert"
        rows={[
          {
            label: "Text",
            icon: Type,
            onPress: () => insert("insert_shape", { kind: "textbox", ...middle(0.5, 0.14) }, true),
          },
          { label: "Picture", icon: Image, onPress: () => afterSheet(addPicture) },
          { label: "Table", icon: Table2, onPress: () => afterSheet(() => open("newTable")) },
          {
            label: "Chart",
            icon: ChartColumn,
            onPress: () => insert("insert_chart", { kind: "column", ...middle(0.6, 0.6) }),
          },
          {
            label: "Rectangle",
            icon: Square,
            onPress: () => insert("insert_shape", { kind: "rectangle", ...middle(0.3, 0.3) }),
          },
          {
            label: "Oval",
            icon: Circle,
            onPress: () =>
              insert("insert_shape", { kind: "oval", ...middle((0.3 * height) / width, 0.3) }),
          },
          {
            label: "Line",
            icon: Minus,
            onPress: () => insert("insert_shape", { kind: "line", ...middle(0.4, 0) }),
          },
          {
            label: "Arrow",
            icon: ArrowUpRight,
            onPress: () => insert("insert_shape", { kind: "arrow", ...middle(0.4, 0) }),
          },
        ]}
      />
      <ActionSheet open={step === "slide"} onClose={close} label="Slide" rows={slideRows} />
      <ActionSheet
        open={step === "table"}
        onClose={close}
        label="Rows and columns"
        rows={tableRows}
      />
      <BottomSheet open={step === "layout"} onClose={close} title="Layout" footer={footer}>
        {parts.layouts.map(({ id, name }) => (
          <OptionRow
            key={id}
            label={name}
            selected={id === parts.layout}
            onPress={() => {
              close();
              void act("change_layout", { layout: id });
            }}
          />
        ))}
      </BottomSheet>
      <BottomSheet
        open={step === "notes"}
        onClose={close}
        title="Notes"
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            <Button size="lg" label="Cancel" className="flex-1" onPress={close} />
            <Button
              size="lg"
              variant="primary"
              label="Save"
              className="flex-1"
              onPress={() => {
                close();
                void act("set_notes", { text: notes });
              }}
            />
          </View>
        }
      >
        <View className="px-4 py-1">
          <TextField
            label="What to say on this slide"
            value={notes}
            onChangeText={setNotes}
            multiline
            autoFocus
            className="max-h-52 min-h-28"
          />
        </View>
      </BottomSheet>
      <BottomSheet
        open={step === "newTable"}
        onClose={close}
        title="Table"
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            <Button size="lg" label="Cancel" className="flex-1" onPress={close} />
            <Button
              size="lg"
              variant="primary"
              label="Add"
              className="flex-1"
              onPress={() => {
                close();
                insert("insert_table", { ...size, ...middle(0.8, Math.min(0.7, size.rows * 0.1)) });
              }}
            />
          </View>
        }
      >
        <Stepper
          label="Rows"
          value={size.rows}
          max={20}
          onChange={(rows) => setSize({ ...size, rows })}
        />
        <Stepper
          label="Columns"
          value={size.cols}
          max={12}
          onChange={(cols) => setSize({ ...size, cols })}
        />
      </BottomSheet>
      <BottomSheet open={step === "text"} onClose={close} title="Text" footer={footer}>
        <Stepper
          label="Size"
          value={format?.size ?? 18}
          max={400}
          onChange={(points) => text("text_set_run", { setting: 1, value: String(points) })}
        />
        <View className="px-4 py-2">
          <ChoiceGroup
            label="Alignment"
            value={format?.align || "l"}
            options={[
              { value: "l", label: "Left" },
              { value: "ctr", label: "Center" },
              { value: "r", label: "Right" },
              { value: "just", label: "Justify" },
            ]}
            onChange={(align) => paragraphs(0, align)}
          />
        </View>
        <SwatchRow
          label="Color"
          value={unknown}
          swatches={inks.slice(1)}
          onChange={(hex) => text("text_set_run", { setting: 2, value: colorOf(hex) })}
        />
        <View className="pt-2">
          <OptionRow
            label="Clear formatting"
            onPress={() => text("text_set_run", { setting: 5, value: "" })}
          />
        </View>
      </BottomSheet>
      <BottomSheet open={step === "look"} onClose={close} title="Fill and line" footer={footer}>
        <SwatchRow
          label="Fill"
          value={now.fill ?? unknown}
          swatches={fills}
          onChange={(hex) => {
            setPicked({ ...now, node, fill: hex ?? "" });
            void act("set_shape_fill", { node, spec: colorOf(hex) }, same);
          }}
        />
        <SwatchRow
          label="Line"
          value={now.line ?? unknown}
          swatches={[{ name: "None" }, ...inks.slice(1)]}
          onChange={(hex) => {
            setPicked({ ...now, node, line: hex ?? "" });
            void act("set_shape_outline", { node, what: 0, value: colorOf(hex) }, same);
          }}
        />
        <View className="flex-row gap-2 px-4 pt-3 pb-1">
          {(
            [
              ["Thin", 1],
              ["Medium", 2.25],
              ["Thick", 4.5],
            ] as const
          ).map(([label, wide]) => (
            <Button
              key={label}
              label={label}
              className="flex-1"
              onPress={() =>
                void act("set_shape_outline", { node, what: 1, value: String(wide * point) }, same)
              }
            />
          ))}
        </View>
      </BottomSheet>
      <BottomSheet
        open={step === "order"}
        onClose={close}
        title="Order and rotation"
        footer={footer}
      >
        {["Bring to front", "Bring forward", "Send backward", "Send to back"].map(
          (label, order) => (
            <OptionRow
              key={label}
              label={label}
              onPress={() => void act("arrange_order", { node, order }, same)}
            />
          ),
        )}
        {shape?.canResize ? (
          <Stepper
            label="Rotation"
            value={Math.round(shape.rotation) % 360}
            min={-360}
            max={720}
            step={15}
            onChange={turn}
          />
        ) : null}
      </BottomSheet>
    </View>
  );
}
