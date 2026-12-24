import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "./kept";

/** Holds back the notifications about messages, tasks and agents on this phone, whichever account is open. */
export const useDoNotDisturb = create<{ on: boolean }>()(persist((): { on: boolean } => ({ on: false }), { name: "do-not-disturb", storage: keptOnPhone("phone") }));
