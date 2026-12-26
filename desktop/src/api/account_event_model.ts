export interface AccountEvent {
  topic: string;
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
    [
      "reset",
      "runs",
      "invocations",
      "jobs",
      "runtime",
      "agents",
      "interventions",
      "usage",
      "library-renditions",
      "device-pairing",
      "devices",
      "conversation-titles",
      "conversation",
      "bot",
      "bot_job",
      "bot_question",
      "queued_message",
      "memory",
      "memory_file",
      "security.new_sign_in",
      "security.session_revoked",
      "security.second_factor_changed",
      "security.device_confirmation_requested",
      "security.device_confirmed",
    ].includes(event.topic) &&
    shortText(event.id) &&
    shortText(event.session_id) &&
    shortText(event.name) &&
    shortText(event.platform)
  );
}
