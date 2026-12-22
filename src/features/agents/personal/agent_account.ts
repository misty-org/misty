import { useUserStore } from "@/features/account/core";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";

export const agentAccountId = (): string => {
  const { me, accountId } = useUserStore.getState();
  return me?.id || accountId;
};

export const isSignedIn = (): boolean => Boolean(useUserStore.getState().me?.id);

export const useAgentAccountId = (): string =>
  useUserStore((state) => state.me?.id || state.accountId);

let telling = false;

export function startTellingNativeTheAccount() {
  if (telling || !hasTauriInternals()) return;
  telling = true;
  const tell = (account: string) =>
    void invoke("agent_window_account", { account }).catch(() => undefined);
  let current = agentAccountId();
  tell(current);
  useUserStore.subscribe(() => {
    const next = agentAccountId();
    if (next === current) return;
    current = next;
    tell(next);
  });
}
