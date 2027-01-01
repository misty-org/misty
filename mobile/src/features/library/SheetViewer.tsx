import { Button, IconButton, KeyboardPage, Press, Text, TextField, cn } from "@misty-ui/mobile";
import { Plus } from "lucide-react-native";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  Keyboard,
  ScrollView,
  View,
  type ScrollViewInstance,
  type TextInputInstance,
} from "react-native";
import {
  sheetCell,
  sheetGrid,
  type OfficeFile,
  type SheetCell,
  type SheetGrid,
} from "../../../modules/office";
import { useEditFrame } from "./edit/frame";
import { useFreshKeyboard } from "./edit/freshKeyboard";
import { cellClipboard } from "./edit/cellClipboard";
import type { Keeper } from "./edit/keeper";
import { useSortedKeys } from "./edit/nextWords";
import { SheetTabMenu, SheetTools } from "./edit/SheetTools";
import { SheetGridView, columnName, type Cells } from "./SheetGridView";

/** A cell, and what is in it once that is read. */
type Here = { row: number; col: number; endRow: number; input?: string };

/** A workbook, one sheet at a time. Tapping a cell picks it, and tapping it again types in it. */
export function SheetViewer({
  book,
  plain,
  keep,
}: {
  book: OfficeFile<"sheets">;
  plain: boolean;
  keep?: Keeper;
}) {
  const [info, setInfo] = useState(book.opened);
  const [chosen, setSheet] = useState(info.sheets[0]?.index ?? 0);
  // Undo can take away the sheet that is open.
  const sheet = info.sheets.some((item) => item.index === chosen)
    ? chosen
    : (info.sheets[0]?.index ?? 0);
  const [shown, setShown] = useState<{ sheet: number; grid: SheetGrid }>();
  const [cell, showCell] = useState<SheetCell>();
  /** The cell the field is on, for a key that comes before it is shown. */
  const here = useRef<Here>(undefined);
  /** The field has left a cell, and the next one isn't read yet. */
  const [moving, setMoving] = useState(false);
  const [picked, setPicked] = useState<Cells>();
  const [typed, showTyped] = useState<string>();
  const [editing, setEditing] = useState(false);
  /** The same words, for a key that comes before they are shown. */
  const words = useRef<string>(undefined);
  const setTyped = (next?: string) => {
    words.current = next;
    showTyped(next);
  };
  const keys = useSortedKeys();
  const inField = typed ?? (moving ? "" : (cell?.input ?? ""));
  const heard = useFreshKeyboard(inField);
  const [typing, setTyping] = useState(false);
  const [problem, setProblem] = useState<string>();
  const [menu, setMenu] = useState<number>();
  const field = useRef<TextInputInstance>(null);
  const tabRow = useRef<ScrollViewInstance>(null);
  const line = useRef<Promise<unknown>>(Promise.resolve());

  useEffect(() => {
    let wanted = true;
    void sheetGrid(book, sheet)
      .then((grid) => wanted && setShown({ sheet, grid }))
      .catch(() => undefined);
    return () => {
      wanted = false;
    };
  }, [book, info.revision, sheet]);

  /** The file isn't closed before this is done, even when the page is left first. */
  const hold = <Work extends Promise<unknown>>(work: Work) => keep?.hold(work) ?? work;
  const save = useCallback(
    () => keep?.changed(async (uri) => (await book.save("save", uri)).size),
    [book, keep],
  );
  /** One step after another, so a formula never reads a cell that is still being written. */
  const inLine = <Answer,>(work: () => Promise<Answer>): Promise<Answer | undefined> => {
    const done = line.current.then(async () => {
      try {
        const answer = await work();
        setProblem(undefined);
        return answer;
      } catch (error) {
        setProblem(error instanceof Error ? error.message : "This couldn't be changed.");
        return undefined;
      }
    });
    line.current = done;
    return hold(done);
  };
  const setCell = (next?: SheetCell) => {
    here.current = next && { row: next.row, col: next.col, endRow: next.endRow, input: next.input };
    showCell(next);
    setMoving(false);
  };
  const read = async (on: number, row: number, col: number) => {
    const found = await sheetCell(book, on, row, col);
    setCell(found);
    return found;
  };
  const change = async (action: string, payload?: Record<string, unknown>) => {
    const { info: next, extra } = await book.act(action, payload);
    setInfo(next);
    save();
    return { next, extra };
  };
  /** What is still in the field goes into its cell first, so it is changed too and never written over the change. */
  const act = (action: string, payload?: Record<string, unknown>) =>
    hold(
      (async () => {
        if (!(await enter())) return undefined;
        return inLine(async () => {
          const { next, extra } = await change(action, payload);
          const on = here.current;
          if (on?.input !== undefined && next.sheets.some((item) => item.index === sheet))
            await read(sheet, on.row, on.col);
          return extra;
        });
      })(),
    );
  const history = (step: "undo" | "redo") => {
    // Words that are still in the field are the last thing that was done.
    if (step === "undo" && words.current !== undefined) return setTyped(undefined);
    void inLine(async () => {
      setInfo(await book[step]());
      save();
      if (cell) await read(sheet, cell.row, cell.col).catch(() => pick(undefined));
    });
  };

  const pick = (next?: SheetCell) => {
    if (next) setEditing(true);
    setCell(next);
    setPicked(next && { row: next.row, col: next.col, endRow: next.endRow, endCol: next.endCol });
  };
  /** What was typed and isn't in its cell yet, and takes it out of the field. */
  const take = () => {
    const on = here.current;
    const input = words.current;
    setTyped(undefined);
    if (!on || input === undefined || input === on.input) return undefined;
    const { row, col, input: known } = on;
    // Typed before the cell was read, it goes behind what the cell already has.
    return {
      input,
      write: async () =>
        change("setCell", {
          sheet,
          row,
          col,
          input:
            known === undefined ? (await sheetCell(book, sheet, row, col)).input + input : input,
        }),
    };
  };
  /** Puts what was typed in its cell. When the sheet won't have it, it stays in the field to be corrected. */
  const enter = async () => {
    const on = here.current;
    const typed = take();
    if (!typed) return true;
    const entered = await inLine(async () => {
      await typed.write();
      const now = here.current;
      if (now?.input !== undefined) await read(sheet, now.row, now.col);
      return true;
    });
    if (!entered && here.current === on && words.current === undefined) setTyped(typed.input);
    return Boolean(entered);
  };
  /** Takes the field to another cell at once. What is typed before that cell is read goes behind its words. */
  const goTo = (row: number, col: number, show: (next: SheetCell) => void = pick) => {
    const on = here.current;
    keys.left(words.current ?? on?.input ?? "");
    const typed = take();
    const next: Here = { row, col, endRow: row };
    here.current = next;
    setMoving(true);
    return inLine(async () => {
      try {
        await typed?.write();
      } catch (error) {
        if (here.current === next) {
          here.current = on;
          setMoving(false);
          setTyped(typed?.input);
        }
        throw error;
      }
      if (here.current !== next) return;
      const found = await sheetCell(book, sheet, row, col);
      if (here.current !== next) return;
      keys.came(found.input);
      show(found);
      if (words.current !== undefined) setTyped(found.input + words.current);
    });
  };
  // Leaving the page with something typed keeps it too. Only leaving does: this cell isn't left
  // for any other reason.
  const left = useRef(enter);
  useEffect(() => {
    left.current = enter;
  });
  useEffect(() => () => void left.current(), []);

  const tap = (row: number, col: number) => {
    // While a formula waits for a value, a tapped cell is that value.
    const formula = words.current;
    if (typing && formula?.startsWith("=") && /[=(,+\-*/^&<>:]\s*$/.test(formula))
      return setTyped(`${formula}${columnName(col)}${row + 1}`);
    const again =
      !moving &&
      cell &&
      row >= cell.row &&
      row <= cell.endRow &&
      col >= cell.col &&
      col <= cell.endCol;
    if (again && keep) {
      setPicked({ row: cell.row, col: cell.col, endRow: cell.endRow, endCol: cell.endCol });
      return field.current?.focus();
    }
    void goTo(row, col);
  };
  /** Holding one of the picked cells keeps them all picked. */
  const pickHeld = (row: number, col: number) => {
    if (
      picked &&
      row >= picked.row &&
      row <= picked.endRow &&
      col >= picked.col &&
      col <= picked.endCol
    )
      return;
    Keyboard.dismiss();
    void goTo(row, col);
  };
  const ask = (action: string, payload?: Record<string, unknown>) =>
    hold(
      (async () =>
        (await enter())
          ? inLine(async () => (await book.act(action, payload)).extra)
          : undefined)(),
    );
  const clipboard =
    keep && picked && cellClipboard({ session: book.session, sheet, picked, act, ask });
  const pickCells = (cells: Cells) => {
    const first = !cell || cells.row !== picked?.row || cells.col !== picked.col;
    if (first) void goTo(cells.row, cells.col, setCell);
    else if (words.current !== undefined) void enter();
    setPicked(cells);
  };
  /** Enter goes to the cell below. The next one can come before that cell is read, so where the field is moves at once. */
  const down = () => {
    const on = here.current;
    if (on) void goTo(on.endRow + 1, on.col);
  };
  const open = async (index: number) => {
    if (!(await enter())) return;
    pick(undefined);
    setSheet(index);
  };
  const actOnSheets = async (action: string, payload?: Record<string, unknown>) => {
    if (!(await enter())) return;
    pick(undefined);
    const known = new Set(info.sheets.map((item) => item.name));
    await inLine(async () => {
      const { info: next } = await book.act(action, payload);
      setInfo(next);
      setEditing(true);
      save();
      if (action === "moveSheet") setSheet(payload!.to as number);
      else {
        const made = next.sheets.find((item) => !known.has(item.name));
        if (made) setSheet(made.index);
        else if (action === "deleteSheet")
          setSheet(next.sheets[Math.min(payload!.index as number, next.sheets.length - 1)]!.index);
      }
    });
  };

  useEditFrame(Boolean(keep && editing), {
    canUndo: info.canUndo || typed !== undefined,
    canRedo: info.canRedo,
    undo: () => history("undo"),
    redo: () => history("redo"),
    done: () => {
      Keyboard.dismiss();
      void enter().then((entered) => {
        if (!entered) return;
        setEditing(false);
        pick(undefined);
        return keep?.flush();
      });
    },
  });

  const tabs = info.sheets.length > 1 || (keep && !plain);
  const grid = shown?.sheet === sheet ? shown.grid : undefined;
  const many = cell && picked && (picked.endRow !== cell.endRow || picked.endCol !== cell.endCol);
  const place = (row: number, col: number) => `${columnName(col)}${row + 1}`;
  return (
    <KeyboardPage
      foot={
        cell || tabs || problem ? (
          <View className="border-t-[0.5px] border-charcoal-border pt-2">
            {problem ? (
              <Text size="meta" tone="danger" className="px-4 pb-1">
                {problem}
              </Text>
            ) : null}
            {cell ? (
              <View className="flex-row items-center gap-2 px-3">
                <Text weight="medium" tone="muted" className="min-w-9 text-center tabular-nums">
                  {place(cell.row, cell.col)}
                  {many ? `:${place(picked.endRow, picked.endCol)}` : ""}
                </Text>
                {keep ? (
                  <TextField
                    ref={field}
                    label="Empty"
                    accessibilityLabel={`Cell ${place(cell.row, cell.col)}`}
                    value={inField}
                    onChangeText={(text) => {
                      heard(text);
                      setTyped(keys.read(text));
                    }}
                    onFocus={() => setTyping(true)}
                    onBlur={() => setTyping(false)}
                    onSubmitEditing={down}
                    submitBehavior="submit"
                    returnKeyType="next"
                    autoCapitalize="none"
                    autoCorrect={false}
                    className="min-w-0 flex-1"
                  />
                ) : (
                  <Text selectable className="min-w-0 flex-1 py-2">
                    {cell.input || "Empty"}
                  </Text>
                )}
                {typing ? (
                  <Button
                    size="lg"
                    variant="primary"
                    label="Enter"
                    onPress={() => void enter().then((entered) => entered && Keyboard.dismiss())}
                  />
                ) : cell.formula ? (
                  <Text weight="medium" tone="bright" className="max-w-32 tabular-nums" oneLine>
                    {cell.display}
                  </Text>
                ) : null}
              </View>
            ) : null}
            {keep && cell && picked && grid && !typing ? (
              <SheetTools
                session={book.session}
                sheet={sheet}
                grid={grid}
                cell={cell}
                picked={picked}
                plain={plain}
                act={act}
                ask={ask}
              />
            ) : null}
            {tabs && !typing ? (
              <View className="min-h-9 flex-row items-center gap-1 px-3">
                <ScrollView
                  ref={tabRow}
                  horizontal
                  showsHorizontalScrollIndicator={false}
                  className="flex-1"
                  contentContainerClassName="gap-1"
                >
                  {info.sheets.map(({ index, name }) => {
                    const selected = index === sheet;
                    return (
                      <Press
                        key={index}
                        scrolls
                        accessibilityRole="tab"
                        accessibilityLabel={name}
                        accessibilityHint={selected && keep ? "Opens the sheet's menu" : undefined}
                        accessibilityState={{ selected }}
                        // A sheet that was just made shows its tab, however many there are.
                        onLayout={({ nativeEvent: { layout } }) =>
                          selected &&
                          tabRow.current?.scrollTo({
                            x: Math.max(0, layout.x - 72),
                            animated: true,
                          })
                        }
                        wash="rounded-lg bg-row-active"
                        className={cn(
                          "min-h-9 justify-center rounded-lg px-3",
                          selected && "bg-control-hover",
                        )}
                        onPress={() => (selected ? keep && setMenu(index) : void open(index))}
                      >
                        <Text weight="medium" tone={selected ? "bright" : "muted"}>
                          {name}
                        </Text>
                      </Press>
                    );
                  })}
                </ScrollView>
                {keep && !plain ? (
                  <IconButton
                    label="Add a sheet"
                    icon={Plus}
                    onPress={() => void actOnSheets("addSheet", {})}
                  />
                ) : null}
              </View>
            ) : null}
          </View>
        ) : undefined
      }
    >
      <View className="flex-1">
        {shown ? (
          <SheetGridView
            key={shown.sheet}
            book={book}
            sheet={shown.sheet}
            grid={shown.grid}
            revision={info.revision}
            picked={shown.sheet === sheet ? picked : undefined}
            onCell={tap}
            onPick={keep && pickCells}
            onHold={keep && pickHeld}
            actions={
              clipboard && [
                { label: "Cut", onPress: clipboard.cut },
                { label: "Copy", onPress: clipboard.copy },
                { label: "Paste", onPress: () => void clipboard.paste() },
                { label: "Clear", onPress: clipboard.clear },
              ]
            }
          />
        ) : null}
      </View>
      <SheetTabMenu
        at={menu}
        sheets={info.sheets}
        onClose={() => setMenu(undefined)}
        act={actOnSheets}
      />
    </KeyboardPage>
  );
}
