import { useCallStore } from "@misty/work/calls/call_store";

export function endCallsForAccountReset() {
  useCallStore.getState().leave();
  useCallStore.setState({ active: null, speaking: [], mic: null, audio: null });
}
