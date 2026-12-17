// T3 Code useThreadLifecycle.tsx (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Keep manual indicators separate from monotonically increasing server receipts.
import { create } from "zustand";
import { useCallback } from "react";
import { readAPIAccountId, readAPISessionGeneration } from "@/api/client/session";
import { currentProfile, currentWindowId } from "@/features/app-windows";
import type { AgentThreadRow } from "./thread_types";

type Marker = { seq: number; unread: boolean };
type ReadRow = Pick<
  AgentThreadRow,
  "space_id" | "conversation_id" | "id" | "last_seq" | "read_seq"
>;
const useReadState = create<{ owner?: string; markers: Record<string, Marker> }>(() => ({
  markers: {},
}));
const session = () =>
  JSON.stringify([
    readAPIAccountId(),
    readAPISessionGeneration(),
    currentProfile().id,
    currentWindowId(),
  ]);
function key(row: ReadRow, project: string) {
  return JSON.stringify([row.space_id, project, row.conversation_id, row.id]);
}
function unread(
  row: ReadRow,
  project: string,
  state: ReturnType<typeof useReadState.getState>,
  owner: string,
) {
  const mark = state.owner === owner ? state.markers[key(row, project)] : undefined;
  return mark?.seq === row.last_seq ? mark.unread : row.last_seq > row.read_seq;
}
export function useThreadUnread() {
  const state = useReadState();
  const owner = state.owner ? session() : "";
  return useCallback(
    (row: ReadRow, project: string) => unread(row, project, state, owner),
    [owner, state],
  );
}
export function toggleThreadRead(row: ReadRow, project: string) {
  const owner = session();
  const state = useReadState.getState();
  const next = !unread(row, project, state, owner);
  const markers = state.owner === owner ? state.markers : {};
  useReadState.setState({
    owner,
    markers: { ...markers, [key(row, project)]: { seq: row.last_seq, unread: next } },
  });
  return next;
}
