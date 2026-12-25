import { create } from "zustand";

export type Tab = "work" | "calendar" | "chats" | "tasks" | "library";

/** The open tab. It is kept here because the tabs move into a column of their own as an iPad's window gets wider. */
export const useHomeTab = create<{ tab: Tab }>(() => ({ tab: "work" }));
export const openTab = (tab: Tab) => useHomeTab.setState({ tab });
