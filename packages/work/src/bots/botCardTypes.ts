export type BotPermissionMode = "ask" | "approved_ahead" | "bypass";

export type BotSiteMode = "my_sites" | "open_web";

export type BotSiteConfig = {
  origin: string;
  label: string;
  mode: BotSiteMode;
  click_allowed?: boolean;
};

export type BotCardSpec = {
  job: string;
  /** How the Bot talks, in the owner's words. */
  manner?: string;
  provider: string;
  model: string;
  usual_space_id: string | null;
  allowed_spaces: string[];
  allowed_projects: string[];
  sites: BotSiteConfig[];
  open_web_enabled: boolean;
  open_web_search_engine?: string;
  command_line_enabled: boolean;
  allowed_network_hosts: string[];
  approved_actions: string[];
  permission_mode: BotPermissionMode;
  daily_minutes_limit: number;
  daily_usd_limit_cents: number;
  default_device_id: string | null;
  automations_summary: string[];
  /** MCP service identifiers explicitly authorized for this Bot. Left out when empty. */
  allowed_mcp_servers?: string[];
  /** Commands and apps run in a small computer of the Bot's own. Left out when off. */
  own_computer?: boolean;
};

export type SignedBotRecord = {
  id: string;
  server_id: string;
  owner_user_id: string;
  name: string;
  avatar: string;
  thread_id: string;
  /** The Bot that shares a big job out to the others. One per owner. */
  is_lead: boolean;
  provider: string;
  model: string;
  instructions: string;
  default_device_id: string | null;
  usual_space_id: string | null;
  permission_mode: BotPermissionMode;
  daily_minutes_limit: number;
  daily_usd_limit_cents: number;
  card_version: number;
  card: BotCardSpec;
  card_signature: string;
  signed_by_device_id: string;
  signed_at: string | null;
  requires_reconfirm: boolean;
  disabled_at: string | null;
  revision: number;
  archived_at: string | null;
  created_at: string;
  updated_at: string;
};

export type BotCardVersionRecord = {
  id: string;
  bot_id: string;
  card_version: number;
  card: BotCardSpec;
  card_signature: string;
  signed_by_device_id: string;
  created_at: string;
};
