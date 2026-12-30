/** Every kind of news the server sends about an account. One that isn't here is dropped, so a new one belongs here too. */
const topics = [
  "reset",
  "runs",
  "conversation",
  "shared_build_chat",
  "shared_build_chat_here",
  "build_threads",
  "drafts",
  "queued_message",
  "workspaces",
  "permissions",
  "waiting",
  "calendar",
  "owner_page",
  "bot",
  "bot_job",
  "bot_question",
  "bot_conversations",
  "bot_exchange",
  "bot_group",
  "security.new_sign_in",
  "security.session_revoked",
  "security.second_factor_changed",
  "security.device_confirmation_requested",
  "security.device_confirmed",
  "security.device_revoked",
  "security.stop_all_bots",
  "security.recovery_started",
  "security.recovery_completed",
  "security.recovery_canceled",
] as const;

export type AccountTopic = (typeof topics)[number];

export interface AccountEvent {
  topic: AccountTopic;
  id?: string;
  session_id?: string;
  name?: string;
  platform?: string;
}
export type Subscriber = (event: AccountEvent) => void;

const shortText = (value: unknown) =>
  value === undefined || (typeof value === "string" && value.length <= 200);

export function validEvent(value: unknown): value is AccountEvent {
  if (!value || typeof value !== "object") return false;
  const event = value as AccountEvent;
  return (
    topics.includes(event.topic) &&
    shortText(event.id) &&
    shortText(event.session_id) &&
    shortText(event.name) &&
    shortText(event.platform)
  );
}
