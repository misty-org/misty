import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";

/** A copy or a move as the list of transfers remembers it. */
export type Transfer = {
  id: string;
  label: string;
  /** "running" also stands for one that Misty was closed on, once it isn't going on any more. */
  state: "running" | "done" | "failed" | "stopped";
  /** A computer does it by itself, so it went on without Misty. */
  alone: boolean;
  /** What went wrong, or something to know about how it went. */
  line?: string;
  at: number;
  /** The places it reached, by their IDs. */
  places: readonly string[];
};

type Store = { transfers: Transfer[] };
export const useTransfers = create<Store>()(persist((): Store => ({ transfers: [] }), { name: "transfers", storage: keptOnPhone<Store>() }));

const most = 200;
const week = 7 * 24 * 60 * 60 * 1000;

/** Writes down how a transfer is now. The newest come first. */
export const noteTransfer = (transfer: Transfer) =>
  useTransfers.setState(({ transfers }) => ({
    transfers: [transfer, ...transfers.filter(({ id, at }) => id !== transfer.id && at > Date.now() - week)].slice(0, most),
  }));

/** Clears the list, apart from those in `going`. */
export const clearTransfers = (going: ReadonlySet<string>) =>
  useTransfers.setState(({ transfers }) => ({ transfers: transfers.filter(({ id }) => going.has(id)) }));

/** Forgets the transfers that reached a place this is true for. */
export const forgetTransfers = (gone: (placeId: string) => boolean) =>
  useTransfers.setState(({ transfers }) => ({ transfers: transfers.filter(({ places }) => !places.some(gone)) }));
