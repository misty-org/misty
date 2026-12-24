import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/model/kept";

type Store = { wrap: boolean };

/** Whether long lines of code go on below. It starts on, as on the desktop. */
export const useWordWrap = create<Store>()(persist((): Store => ({ wrap: true }), { name: "word_wrap", storage: keptOnPhone<Store>("phone") }));

export const toggleWordWrap = () => useWordWrap.setState(({ wrap }) => ({ wrap: !wrap }));
