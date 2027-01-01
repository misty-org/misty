import { create } from "zustand";

/** Something that happened, for the person to know wherever they are in the app. */
export type Passing = {
  /** The same thing said again takes the place of the first. */
  id: string;
  message: string;
  tone?: "default" | "error";
  action?: { label: string; onPress: () => void };
  /** It stays until it is closed. */
  stays?: boolean;
  onClose?: () => void;
};

/** What waits to be read. The first one shows. */
export const usePassing = create<{ waiting: Passing[] }>(() => ({ waiting: [] }));

export const say = (news: Passing) => usePassing.setState(({ waiting }) => ({ waiting: [...waiting.filter((item) => item.id !== news.id), news] }));

/** It isn't news any more. */
export const unsay = (id: string) => usePassing.setState(({ waiting }) => (waiting.some((item) => item.id === id) ? { waiting: waiting.filter((item) => item.id !== id) } : {}));
