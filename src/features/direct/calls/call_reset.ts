import { useCallStore } from "./call_store";

export function endCallsForAccountReset() {
  useCallStore.getState().leave();
  useCallStore.setState({ active: null, speaking: [], mic: null, audio: null });
}
