import { useAccountPresence, type AccountPresence } from "@/shared/lib/accountPresence";
import { useStatusStore } from "./statusStore";

function formatCustom(emoji?: string, text?: string): string {
  return [emoji?.trim(), text?.trim()].filter(Boolean).join(" ");
}

function mirror(state: ReturnType<typeof useStatusStore.getState>) {
  const byUser: Record<string, AccountPresence> = {};
  const customByUser: Record<string, string> = {};
  const activityByUser: Record<string, string> = {};
  for (const [userId, status] of Object.entries(state.byUser)) {
    byUser[userId] = status.status;
    const custom = formatCustom(status.custom_emoji, status.custom_text);
    if (custom) customByUser[userId] = custom;
    if (status.activity) activityByUser[userId] = status.activity;
  }
  const myCustom = formatCustom(state.mine.custom_emoji, state.mine.custom_text);
  const myActivity = state.mine.share_activity ? (state.mine.activity ?? "") : "";
  useAccountPresence.setState({ byUser, customByUser, activityByUser, myCustom, myActivity });
}

mirror(useStatusStore.getState());
useStatusStore.subscribe((state, previous) => {
  if (state.byUser !== previous.byUser || state.mine !== previous.mine) mirror(state);
});
