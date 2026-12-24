import { beforeEach, expect, test, vi } from "vitest";

vi.mock("expo-file-system", () => import("./phone_files"));

import { holdAll, run, useCopies } from "../copy_list";
import { clearTransfers, forgetTransfers, useTransfers } from "../transfers";

const labels = { doing: "Copying", done: "Copied", failed: "Couldn't copy" };
const last = () => useCopies.getState().copies.at(-1)!;

beforeEach(() => {
  useCopies.setState({ copies: [], held: false });
  useTransfers.setState({ transfers: [] });
});

test("a paused copy waits before its next file and then goes on", async () => {
  const done: number[] = [];
  let first: (() => void) | undefined;
  run({
    labels, alone: false, here: true, places: ["one"], rests: true,
    act: async (_, __, rest) => {
      for (const file of [1, 2]) {
        await rest();
        if (file === 1) await new Promise<void>((go) => (first = go));
        done.push(file);
      }
    },
  });
  await vi.waitFor(() => expect(first).toBeDefined());
  last().rest!(true);
  first!();
  await vi.waitFor(() => expect(done).toEqual([1]));
  await new Promise((go) => setTimeout(go, 20));
  expect(done).toEqual([1]);
  expect(last().state).toBe("paused");
  last().rest!(false);
  await vi.waitFor(() => expect(last().state).toBe("done"));
  expect(done).toEqual([1, 2]);
  expect(useTransfers.getState().transfers).toMatchObject([{ state: "done", label: "Copied" }]);
});

test("nothing new starts while all of them are held", async () => {
  holdAll(true);
  let ran = false;
  run({ labels, alone: false, here: true, places: ["one"], act: async () => void (ran = true) });
  await vi.waitFor(() => expect(last().state).toBe("paused"));
  expect(ran).toBe(false);
  holdAll(false);
  await vi.waitFor(() => expect(ran).toBe(true));
});

test("the list says how each one ended, and forgets the places that are gone", async () => {
  run({ labels, alone: false, here: false, places: ["one"], act: () => Promise.reject(new Error("There isn't enough room.")) });
  await vi.waitFor(() => expect(last().state).toBe("failed"));
  run({ labels, alone: true, here: false, places: ["two"], act: () => new Promise(() => undefined) });
  last().end();
  expect(useTransfers.getState().transfers).toMatchObject([
    { state: "stopped", alone: true },
    { state: "failed", line: "There isn't enough room." },
  ]);
  forgetTransfers((id) => id === "two");
  expect(useTransfers.getState().transfers).toHaveLength(1);
  clearTransfers(new Set());
  expect(useTransfers.getState().transfers).toEqual([]);
});
