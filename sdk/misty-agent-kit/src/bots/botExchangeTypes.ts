import type { BotPermissionMode } from "./botCardTypes.js";

export type BotExchangeKind = "ask" | "delegate";

export type BotExchangeState =
  | "pending_approval"
  | "queued"
  | "running"
  | "completed"
  | "refused"
  | "expired"
  | "canceled";

export type BotExchangeRecord = {
  id: string;
  kind: BotExchangeKind;
  from_bot_id: string;
  to_bot_id: string;
  from_job_id: string;
  to_job_id: string;
  device_id: string;
  prompt: string;
  response: string;
  state: BotExchangeState;
  effective_mode: BotPermissionMode;
  taint_private: boolean;
  taint_outside: boolean;
  taint_sources: string[];
  working_seconds: number;
  cost_cents: number;
  question_id: string;
  expires_at: string;
  created_at: string;
  finished_at: string | null;
};

export type BotGroupRecord = {
  id: string;
  name: string;
  bot_ids: string[];
  revision: number;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
};

export type BotGroupMessageRecord = {
  id: string;
  group_id: string;
  sender_kind: "owner" | "bot";
  sender_bot_id: string;
  target_bot_id: string;
  exchange_id: string;
  body: string;
  taint_private: boolean;
  taint_outside: boolean;
  created_at: string;
};
