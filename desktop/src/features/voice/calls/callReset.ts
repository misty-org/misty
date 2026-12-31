import { useCallStore } from "@misty/work/calls/callStore";

export function endCallsForAccountReset() {
  useCallStore.getState().leave();
  useCallStore.setState({ active: null, speaking: [], mic: null, audio: null });
}
