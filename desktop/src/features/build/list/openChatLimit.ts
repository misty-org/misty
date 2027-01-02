import { create } from "zustand";
import type { BuildThread } from "@features/build/buildThreads";

/** The chat whose limit is open. The dialog itself loads when one is. */
export const useLimitDialog = create<{ thread: BuildThread | null }>(() => ({ thread: null }));

export const openChatLimit = (thread: BuildThread) => useLimitDialog.setState({ thread });
