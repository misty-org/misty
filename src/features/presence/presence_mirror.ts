import { useAccountPresence, type AccountPresence } from "@/shared/lib/account_presence";
import { useStatusStore } from "./status_store";

function formatCustom(emoji?: string, text?: string): string {
  return [emoji?.trim(), text?.trim()].filter(Boolean).join(" ");
}

function mirror(state: ReturnType<typeof useStatusStore.getState>) {
  const byUser: Record<string, AccountPresence> = {};
  const customByUser: Record<string, string> = {};
  for (const [userId, status] of Object.entries(state.byUser)) {
    byUser[userId] = status.status;
    const custom = formatCustom(status.custom_emoji, status.custom_text);
    if (custom) customByUser[userId] = custom;
  }
  const myCustom = formatCustom(state.mine.custom_emoji, state.mine.custom_text);
  useAccountPresence.setState({ byUser, customByUser, myCustom });
}

mirror(useStatusStore.getState());
useStatusStore.subscribe((state, previous) => {
  if (state.byUser !== previous.byUser || state.mine !== previous.mine) mirror(state);
});
