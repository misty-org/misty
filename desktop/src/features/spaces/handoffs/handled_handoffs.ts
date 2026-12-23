import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

const keep = 500;
const none: readonly string[] = [];
const scopeKey = (accountId: string, spaceId: string) => `${accountId}.${spaceId}`;

const ids = (value: unknown) =>
  Array.isArray(value) ? value.filter((id): id is string => typeof id === "string") : undefined;

const handled = createDeviceSettingMap<string[]>({
  scope: "spaces.handoffs.handled",
  limit: 100,
  normalize: (stored) => ids(stored)?.slice(-keep),
});

export function markHandoffHandled(accountId: string, spaceId: string, messageId: string) {
  if (!accountId) return;
  const scope = scopeKey(accountId, spaceId);
  if (handled.get(scope)?.includes(messageId)) return;
  handled.set(scope, (current = []) =>
    current.includes(messageId) ? current : [...current, messageId].slice(-keep),
  );
}

export function useHandledHandoffs(accountId: string, spaceId: string): readonly string[] {
  const scope = accountId ? scopeKey(accountId, spaceId) : undefined;
  return handled.useEntry(scope) ?? none;
}
