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
import {
  ALargeSmall,
  ArrowDownAZ,
  Bold,
  ClipboardPaste,
  Copy,
  Eraser,
  Grid2x2,
  Hash,
  Italic,
  Rows3,
  Scissors,
  Strikethrough,
  Underline,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import type { SheetCell, SheetGrid } from "../../../../modules/office";
import { columnName, type Cells } from "../SheetGridView";
import { cellClipboard } from "./cellClipboard";
import { fills, inks } from "./colors";

export type SheetAct = (action: string, payload?: Record<string, unknown>) => Promise<unknown>;
type Step = "text" | "number" | "borders" | "lines" | "sort" | "filter" | "size";
type FilterItem = { value: string; count: number; checked: boolean };

const formats = [
  ["Automatic", "General", ""],
  ["Number", "#,##0.00", "1,234.50"],
  ["Whole number", "#,##0", "1,235"],
  ["Percent", "0%", "45%"],
  ["Dollars", '"$"#,##0.00', "$1,234.50"],
  ["Euros", "[$€-x-euro2]#,##0.00", "€1,234.50"],
  ["Pounds", '"£"#,##0.00', "£1,234.50"],
  ["Date", "yyyy-mm-dd", "2027-01-12"],
  ["Time", "h:mm", "9:00"],
  ["Plain text", "@", ""],
] as const;
const borders = [
  ["all", "All"],
  ["outer", "Around"],
  ["inner", "Between"],
  ["top", "Top"],
  ["bottom", "Bottom"],
  ["none", "None"],
] as const;

/** What can be done to the picked cells. */
export function SheetTools({
  session,
  sheet,
  grid,
  cell,
  picked,
  plain,
  act,
  ask,
}: {
  session: string;
  sheet: number;
  grid: SheetGrid;
  cell: SheetCell;
  picked: Cells;
  /** The file holds only values, so how they look can't be kept. */
  plain: boolean;
  act: SheetAct;
  /** An action that only answers, and changes nothing. */
  ask: SheetAct;
}) {
  const [step, setStep] = useState<Step>();
  const [items, setItems] = useState<FilterItem[]>([]);
  const close = () => setStep(undefined);
  const { style } = cell;
  const range = { sheet, r1: picked.row, c1: picked.col, r2: picked.endRow, c2: picked.endCol };
  const one =
    cell.row === picked.row &&
    cell.col === picked.col &&
    cell.endRow === picked.endRow &&
    cell.endCol === picked.endCol;
  const merged = cell.row !== cell.endRow || cell.col !== cell.endCol;
  const rows = picked.endRow - picked.row + 1;
  const cols = picked.endCol - picked.col + 1;
  const column = columnName(picked.col);
  const look = (patch: Record<string, unknown>) => void act("applyStyle", { ...range, patch });
  const toggle = (name: "bold" | "italic" | "underline" | "strike") => ({
    active: style?.[name] ?? false,
    onPress: () => look({ [name]: !style?.[name] }),
  });

  const clipboard = cellClipboard({ session, sheet, picked, act, ask });
  /** Sorting one cell or column sorts the whole table by it, and leaves its first row on top. */
  const sort = (ascending: boolean) => {
    const whole = one || rows >= grid.usedRows || rows === 1;
    void act("sortRangeMulti", {
      ...(whole
        ? {
            sheet,
            r1: Math.max(0, grid.frozenRows - 1),
            c1: 0,
            r2: grid.usedRows - 1,
            c2: grid.usedCols - 1,
          }
        : range),
      hasHeaders: whole,
      keys: [{ col: picked.col, ascending }],
    });
  };
  const openFilter = async () => {
    const found = (await ask("getFilterColumnValues", { sheet, col: picked.col })) as
      { items: FilterItem[] } | undefined;
    if (!found) return;
    setItems(found.items);
    setStep("filter");
  };
  const several = (count: number, name: string) => (count > 1 ? `${count} ${name}s` : name);
  const lines: ActionRow[] = [
    ...(cols <= grid.usedCols || rows > grid.usedRows
      ? []
      : [
          {
            label: `Add ${several(rows, "row")} above`,
            onPress: () => void act("insertRows", { sheet, at: picked.row, count: rows }),
          },
          {
            label: `Add ${several(rows, "row")} below`,
            onPress: () => void act("insertRows", { sheet, at: picked.endRow + 1, count: rows }),
          },
          {
            label: `Delete ${several(rows, "row")}`,
            danger: true,
            onPress: () => void act("deleteRows", { sheet, at: picked.row, count: rows }),
          },
        ]),
    ...(rows <= grid.usedRows || cols > grid.usedCols
      ? []
      : [
          {
            label: `Add ${several(cols, "column")} to the left`,
            onPress: () => void act("insertCols", { sheet, at: picked.col, count: cols }),
          },
          {
            label: `Add ${several(cols, "column")} to the right`,
            onPress: () => void act("insertCols", { sheet, at: picked.endCol + 1, count: cols }),
          },
          {
            label: `Delete ${several(cols, "column")}`,
            danger: true,
            onPress: () => void act("deleteCols", { sheet, at: picked.col, count: cols }),
          },
        ]),
  ];
  // Cells that aren't whole rows or columns can still add and take away the ones they are in.
  const around: ActionRow[] = lines.length
    ? lines
    : [
        {
          label: "Add a row above",
          onPress: () => void act("insertRows", { sheet, at: picked.row, count: 1 }),
        },
        {
          label: "Add a row below",
          onPress: () => void act("insertRows", { sheet, at: picked.endRow + 1, count: 1 }),
        },
        {
          label: "Add a column to the left",
          onPress: () => void act("insertCols", { sheet, at: picked.col, count: 1 }),
        },
        {
          label: "Add a column to the right",
          onPress: () => void act("insertCols", { sheet, at: picked.endCol + 1, count: 1 }),
        },
        {
          label: `Delete ${several(rows, "row")}`,
          danger: true,
          onPress: () => void act("deleteRows", { sheet, at: picked.row, count: rows }),
        },
        {
          label: `Delete ${several(cols, "column")}`,
          danger: true,
          onPress: () => void act("deleteCols", { sheet, at: picked.col, count: cols }),
        },
      ];
  const frozen = grid.frozenRows > 0 || grid.frozenCols > 0;
  const more: ActionRow[] = [
    ...(rows > 1
      ? [
          {
            label: "Fill down",
            onPress: () =>
              void act("fillRange", {
                sheet,
                srcR1: picked.row,
                srcC1: picked.col,
                srcR2: picked.row,
                srcC2: picked.endCol,
                dstR1: picked.row,
                dstC1: picked.col,
                dstR2: picked.endRow,
                dstC2: picked.endCol,
              }),
          },
        ]
      : []),
    ...(cols > 1
      ? [
          {
            label: "Fill to the right",
            onPress: () =>
              void act("fillRange", {
                sheet,
                srcR1: picked.row,
                srcC1: picked.col,
                srcR2: picked.endRow,
                srcC2: picked.col,
                dstR1: picked.row,
                dstC1: picked.col,
                dstR2: picked.endRow,
                dstC2: picked.endCol,
              }),
          },
        ]
      : []),
    ...(plain
      ? []
      : [
          ...(merged
            ? [{ label: "Split merged cell", onPress: () => void act("unmergeCells", range) }]
            : []),
          ...(!one ? [{ label: "Merge cells", onPress: () => void act("mergeCells", range) }] : []),
          { label: "Column width", onPress: () => afterSheet(() => setStep("size")) },
          frozen
            ? {
                label: "Unfreeze",
                onPress: () => void act("setFreeze", { sheet, rows: 0, cols: 0 }),
              }
            : {
                label:
                  picked.row || picked.col
                    ? `Freeze up to ${column}${picked.row + 1}`
                    : "Freeze the first row",
                onPress: () =>
                  void act("setFreeze", {
                    sheet,
                    rows: picked.row || (picked.col ? 0 : 1),
                    cols: picked.col,
                  }),
              },
        ]),
  ];
  const eachColumn = async (action: string, payload?: Record<string, unknown>) => {
    for (let col = picked.col; col <= Math.min(picked.endCol, picked.col + 99); col++)
      await act(action, { sheet, col, ...payload });
  };
  const width = Math.round(grid.cols[picked.col + 1]! - grid.cols[picked.col]!);
  const footer = (
    <Button size="lg" variant="secondary" label="Done" onPress={close} className="mx-3 mt-2" />
  );
  return (
    <>
      <EditBar label="Cells">
        {plain ? null : (
          <>
            <IconButton
              label="Text, alignment and color"
              icon={ALargeSmall}
              onPress={() => setStep("text")}
            />
            <IconButton label="Bold" icon={Bold} {...toggle("bold")} />
            <IconButton label="Italic" icon={Italic} {...toggle("italic")} />
            <IconButton label="Underline" icon={Underline} {...toggle("underline")} />
            <IconButton label="Strikethrough" icon={Strikethrough} {...toggle("strike")} />
            <EditBarGap />
            <IconButton label="Number format" icon={Hash} onPress={() => setStep("number")} />
            <IconButton label="Borders" icon={Grid2x2} onPress={() => setStep("borders")} />
          </>
        )}
        <IconButton label="Rows and columns" icon={Rows3} onPress={() => setStep("lines")} />
        <IconButton
          label="Sort and filter"
          icon={ArrowDownAZ}
          active={grid.filtered}
          onPress={() => setStep("sort")}
        />
        <EditBarGap />
        <IconButton label="Cut" icon={Scissors} onPress={() => clipboard.cut()} />
        <IconButton label="Copy" icon={Copy} onPress={() => clipboard.copy()} />
        <IconButton label="Paste" icon={ClipboardPaste} onPress={() => void clipboard.paste()} />
        <IconButton label="Clear" icon={Eraser} onPress={() => clipboard.clear()} />
      </EditBar>
      <BottomSheet open={step === "text"} onClose={close} title="Cells" footer={footer}>
        <Stepper
          label="Size"
          value={style?.fontSize ?? 11}
          max={200}
          onChange={(fontSize) => look({ fontSize })}
        />
        <View className="px-4 py-2">
          <ChoiceGroup
            label="Alignment"
            value={style?.align ?? "general"}
            options={[
              { value: "general", label: "Auto" },
              { value: "left", label: "Left" },
              { value: "center", label: "Center" },
              { value: "right", label: "Right" },
            ]}
            onChange={(align) => look({ align: align === "general" ? null : align })}
          />
        </View>
        <SwatchRow
          label="Text color"
          value={style?.fontColor ?? undefined}
          swatches={inks}
          onChange={(fontColor) => look({ fontColor: fontColor ?? null })}
        />
        <SwatchRow
          label="Fill"
          value={style?.fillColor ?? undefined}
          swatches={fills}
          onChange={(fillColor) => look({ fillColor: fillColor ?? null })}
        />
        <View className="pt-2">
          <OptionRow
            many
            label="Wrap text"
            selected={style?.wrap ?? false}
            onPress={() => look({ wrap: !style?.wrap })}
          />
          <OptionRow label="Clear formatting" onPress={() => look({ clearStyle: true })} />
        </View>
      </BottomSheet>
      <BottomSheet open={step === "number"} onClose={close} title="Number format" footer={footer}>
        {formats.map(([label, format, example]) => (
          <OptionRow
            key={label}
            label={label}
            detail={example}
            selected={(style?.numberFormat ?? "General") === format}
            onPress={() => look({ numberFormat: format })}
          />
        ))}
        <View className="flex-row gap-2 px-4 pt-3">
          <Button
            label="Fewer decimals"
            className="flex-1"
            onPress={() => look({ decimalsDelta: -1 })}
          />
          <Button
            label="More decimals"
            className="flex-1"
            onPress={() => look({ decimalsDelta: 1 })}
          />
        </View>
      </BottomSheet>
      <ActionSheet
        open={step === "borders"}
        onClose={close}
        label="Borders"
        rows={borders.map(([border, label]) => ({ label, onPress: () => look({ border }) }))}
      />
      <ActionSheet
        open={step === "lines"}
        onClose={close}
        label="Rows and columns"
        rows={[...around, ...more]}
      />
      <ActionSheet
        open={step === "sort"}
        onClose={close}
        label="Sort and filter"
        rows={[
          { label: `Sort by ${column}, A to Z`, onPress: () => sort(true) },
          { label: `Sort by ${column}, Z to A`, onPress: () => sort(false) },
          ...(grid.filtered
            ? [
                { label: `Filter by ${column}`, onPress: () => afterSheet(openFilter) },
                { label: "Remove filters", onPress: () => void act("toggleAutoFilter", range) },
              ]
            : [
                {
                  label: "Add filters",
                  onPress: () =>
                    void act(
                      "toggleAutoFilter",
                      one
                        ? {
                            sheet,
                            r1: 0,
                            c1: 0,
                            r2: Math.max(1, grid.usedRows - 1),
                            c2: Math.max(0, grid.usedCols - 1),
                          }
                        : range,
                    ),
                },
              ]),
        ]}
      />
      <BottomSheet
        open={step === "filter"}
        onClose={close}
        title={`Show in ${column}`}
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            <Button
              size="lg"
              label="Show all"
              className="flex-1"
              onPress={() => {
                close();
                void act("setFilterColumn", { sheet, col: picked.col, clear: true });
              }}
            />
            <Button
              size="lg"
              variant="primary"
              label="Apply"
              disabled={!items.some((item) => item.checked)}
              className="flex-1"
              onPress={() => {
                close();
                void act("setFilterColumn", {
                  sheet,
                  col: picked.col,
                  values: items.filter((item) => item.checked).map((item) => item.value),
                });
              }}
            />
          </View>
        }
      >
        {items.map((item) => (
          <OptionRow
            key={item.value}
            many
            label={item.value || "Empty"}
            detail={String(item.count)}
            selected={item.checked}
            onPress={() =>
              setItems(
                items.map((other) =>
                  other === item ? { ...item, checked: !item.checked } : other,
                ),
              )
            }
          />
        ))}
      </BottomSheet>
      <BottomSheet
        open={step === "size"}
        onClose={close}
        title={cols > 1 ? "Column widths" : `Width of ${column}`}
        footer={footer}
      >
        <Stepper
          label="Width"
          value={width}
          min={24}
          max={800}
          step={10}
          onChange={(widthPx) => void eachColumn("setColWidth", { widthPx })}
        />
        <OptionRow
          label={cols > 1 ? "Fit what is in them" : "Fit what is in it"}
          onPress={() => void eachColumn("autoFitCol")}
        />
      </BottomSheet>
    </>
  );
}

/** Renames a sheet, moves it, or takes it away. */
export function SheetTabMenu({
  at,
  sheets,
  onClose,
  act,
}: {
  /** The sheet it is for. */
  at?: number;
  sheets: readonly { index: number; name: string }[];
  onClose: () => void;
  act: SheetAct;
}) {
  const [renaming, setRenaming] = useState<{ index: number; name: string }>();
  const place = sheets.findIndex((item) => item.index === at);
  const sheet = sheets[place];
  const before = sheets[place - 1];
  const after = sheets[place + 1];
  const taken =
    renaming &&
    sheets.some(
      (item) =>
        item.index !== renaming.index &&
        item.name.toLowerCase() === renaming.name.trim().toLowerCase(),
    );
  const rename = () => {
    if (!renaming?.name.trim() || taken) return;
    void act("renameSheet", { index: renaming.index, name: renaming.name.trim() });
    setRenaming(undefined);
  };
  return (
    <>
      <ActionSheet
        open={Boolean(sheet)}
        onClose={onClose}
        label={sheet?.name ?? "Sheet"}
        rows={
          sheet
            ? [
                { label: "Rename", onPress: () => afterSheet(() => setRenaming(sheet)) },
                {
                  label: "Duplicate",
                  onPress: () => void act("duplicateSheet", { index: sheet.index }),
                },
                ...(before
                  ? [
                      {
                        label: "Move left",
                        onPress: () =>
                          void act("moveSheet", { from: sheet.index, to: before.index }),
                      },
                    ]
                  : []),
                ...(after
                  ? [
                      {
                        label: "Move right",
                        onPress: () =>
                          void act("moveSheet", { from: sheet.index, to: after.index }),
                      },
                    ]
                  : []),
                ...(sheets.length > 1
                  ? [
                      {
                        label: "Delete",
                        danger: true,
                        onPress: () => void act("deleteSheet", { index: sheet.index }),
                      },
                    ]
                  : []),
              ]
            : []
        }
      />
      <BottomSheet
        open={Boolean(renaming)}
        onClose={() => setRenaming(undefined)}
        title="Rename sheet"
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            <Button
              size="lg"
              label="Cancel"
              className="flex-1"
              onPress={() => setRenaming(undefined)}
            />
            <Button
              size="lg"
              variant="primary"
              label="Rename"
              disabled={!renaming?.name.trim() || taken}
              className="flex-1"
              onPress={rename}
            />
          </View>
        }
      >
        <View className="gap-2 px-4 py-1">
          <TextField
            label="Name"
            autoFocus
            maxLength={31}
            value={renaming?.name ?? ""}
            onChangeText={(name) => renaming && setRenaming({ ...renaming, name })}
            returnKeyType="done"
            onSubmitEditing={rename}
          />
          {taken ? (
            <Text size="meta" tone="danger">
              Another sheet has this name.
            </Text>
          ) : null}
        </View>
      </BottomSheet>
    </>
  );
}
