// What the server's limits mean for the person who meets one, by the code it refuses with.
const storageFull =
  "Your storage is full. Free some space in your Library, or get more: on Misty Cloud, choose a " +
  "larger plan in Plan and billing; on your own server, ask whoever runs it. Nothing already " +
  "stored is lost.";

export const accountLimitMessages: Record<string, string> = {
  device_limit_reached:
    "This account has as many signed-in sessions as its plan allows. Sign out of one you no longer use, then try again.",
  no_devices_allowed:
    "This account reached a limit: it can't add signed-in sessions yet. Ask whoever runs your Misty server.",
  storage_limit_reached: storageFull,
  owner_storage_quota_exceeded: storageFull,
  space_people_limit_reached:
    "This Space has as many people as its server allows. Remove someone first, or ask whoever runs your Misty server.",
  space_agent_limit_reached:
    "This Space has as many agents as its server allows. Take an agent out first, or ask whoever runs your Misty server.",
  space_upload_limit_reached:
    "This file is larger than this Space's server allows. Ask whoever runs your Misty server.",
  space_storage_quota_exceeded:
    "This Space's storage is full. Free some space in it, or ask whoever runs your Misty server. Nothing already stored is lost.",
  spaces_limit_reached:
    "You're in as many Spaces as your plan allows, your own and joined ones together. Leave one, or on Misty Cloud choose a larger plan in Plan and billing.",
  account_suspended:
    "This account is suspended, and its data is kept. Contact whoever runs your Misty server.",
  account_closing:
    "This account is closing and is read-only. You can still open and export everything until it is deleted. Subscribe again to keep it.",
};

export function accountClosingMessage(deleteAt: string | null): string {
  const date = deleteAt ? new Date(deleteAt) : null;
  if (!date || Number.isNaN(date.getTime())) return accountLimitMessages.account_closing!;
  const day = date.toLocaleDateString(undefined, {
    year: "numeric",
    month: "long",
    day: "numeric",
    timeZone: "UTC",
  });
  return (
    "This account is closing and is read-only. " +
    `You can open and export everything until ${day}, when it is deleted. ` +
    "Subscribe again before then to keep it."
  );
}
