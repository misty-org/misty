import * as Clipboard from "expo-clipboard";
import type { Cells } from "../SheetGridView";
import type { SheetAct } from "./SheetTools";

/** What was last copied from a sheet, so pasting it back keeps its formulas and looks. */
let copied: { session: string; text: string; cut: boolean } | undefined;

/** Cut, copy, paste and clear for the picked cells. */
export function cellClipboard({ session, sheet, picked, act, ask }: { session: string; sheet: number; picked: Cells; act: SheetAct; ask: SheetAct }) {
  const range = { sheet, r1: picked.row, c1: picked.col, r2: picked.endRow, c2: picked.endCol };
  const copy = async (cut: boolean) => {
    const answer = (await ask("copyRange", { ...range, cut })) as { tsv: string } | undefined;
    if (!answer) return;
    copied = { session, text: answer.tsv, cut };
    await Clipboard.setStringAsync(answer.tsv);
  };
  return {
    cut: () => void copy(true),
    copy: () => void copy(false),
    paste: async () => {
      const text = await Clipboard.getStringAsync();
      if (!text) return;
      const to = { sheet, startRow: picked.row, startCol: picked.col };
      if (copied?.session === session && copied.text === text) {
        const { cut } = copied;
        await act("pasteSpecial", { ...to, mode: "all" });
        // What was cut has moved. Pasting it again puts down only its words.
        if (cut) copied = undefined;
      } else await act("pasteGrid", { ...to, rows: text.replace(/\r?\n$/, "").split(/\r?\n/).map((line) => line.split("\t")) });
    },
    clear: () => void act("clearRange", { ...range, mode: "contents" }),
  };
}
