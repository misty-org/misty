import { useCallStore } from "@misty/live/calls/callStore";

export function endCallsForAccountReset() {
  useCallStore.getState().leave();
  useCallStore.setState({ active: null, speaking: [], mic: null, audio: null });
}
