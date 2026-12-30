/**
 * The server answers the owner's Bots, calendar, pages and memory with a short code and no words.
 * These are the words people see.
 */
const words: Record<string, string> = {
  conflict: "This changed on another device. Look at the newest version and try again.",
  version_conflict:
    "This changed meanwhile, or another file already has this name. Look at the newest version and try again.",
  invalid_request: "The server couldn’t use this. Check what you entered and try again.",
  forbidden: "You can’t do this.",
  not_found: "This isn’t there anymore.",
  conversations_full: "There is no room for more conversations. Delete old ones first.",
  library_unavailable: "The Library can’t be reached right now. Try again in a moment.",
  // Bots
  space_required: "Choose a Space first.",
  card_signature_required: "This change has to be confirmed on one of your trusted devices.",
  invalid_card_signature:
    "The card’s signature doesn’t match. Open the Bot again and save it again.",
  device_not_confirmed: "Confirm this device on one of your trusted devices first.",
  bot_requires_reconfirm: "This Bot is paused until you check its card and confirm it again.",
  bot_disabled: "This Bot is turned off.",
  daily_limit_exceeded: "This Bot used up its limit for today.",
  job_not_active: "This job isn’t running anymore.",
  question_already_answered: "This was already answered on another device.",
  question_expired: "This question is too old to answer. The Bot has to ask again.",
  invalid_answer_signature: "Your confirmation couldn’t be checked. Try again.",
  automation_limit: "This Bot has as many automations as it can have.",
  already_claimed: "This run already started.",
  wrong_device: "This belongs to another computer.",
  automation_disabled: "Turn this automation on first.",
  script_approval_required: "Approve this automation’s script before it runs.",
  bot_to_bot_disabled:
    "Bots are not allowed to talk to each other. You can allow it in Hub, under Agents.",
  delegation_depth_exceeded: "A Bot that was given work by another Bot can’t pass it on again.",
  same_bot_exchange: "Choose two different Bots.",
  bot_busy: "This Bot is busy with another job.",
  bot_mismatch: "This automation belongs to another Bot.",
  invalid_proof: "This device’s signature couldn’t be checked. Try again.",
  unknown_device: "That computer isn’t signed in to Misty anymore.",
  remote_control_off: "Turn on access from your other devices on that computer first.",
  // Memory
  memory_file_too_large: "This file is too large for memory. Split it into smaller files.",
  memory_quota_exceeded: "Your memory in this Space is full. Move or delete files first.",
  memory_secret_detected:
    "This looks like it contains a password, key or token. Memory never keeps secrets, so take it out first.",
};

/** The words for a code of the server, or nothing when it isn't one of these. */
export const ownerFailureWords = (code: string | undefined): string | undefined =>
  code ? words[code] : undefined;
