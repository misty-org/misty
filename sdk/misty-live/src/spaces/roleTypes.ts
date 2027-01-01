export interface SpaceRoleDef {
  id: string;
  space_id: string;
  name: string;
  color: string;
  icon?: string;
  position: number;
  hoist: boolean;
  mentionable: boolean;
  permissions: SpacePermission[];
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

export interface ChannelOverwrite {
  role_id?: string;
  user_id?: string;
  allow: SpacePermission[];
  deny: SpacePermission[];
}

export type SpacePermission =
  | "administrator"
  | "roles.manage"
  | "channels.manage"
  | "channels.archive"
  | "audit_log.view"
  | "analytics.view"
  | "emoji.manage"
  | "direct.start"
  | "messages.manage"
  | "members.remove"
  | "members.ban"
  | "members.timeout"
  | "space.invite"
  | "space.rename"
  | "messages.read"
  | "messages.write"
  | "messages.react"
  | "messages.pin"
  | "messages.mention_everyone"
  | "polls.manage"
  | "threads.create"
  | "threads.manage"
  | "threads.private"
  | "attachments.upload"
  | "voice.connect"
  | "voice.speak"
  | "voice.video"
  | "voice.screen"
  | "voice.mute"
  | "voice.move"
  | "voice.deafen"
  | "storage.view_own_usage"
  | "artifacts.write"
  | "artifacts.manage"
  | "tasks.manage"
  | "teams.create"
  | "agent_rules.manage"
  | "space.leave"
  | "space.transfer"
  | "space.delete";

export type RoleInput = Partial<
  Pick<SpaceRoleDef, "name" | "color" | "icon" | "hoist" | "mentionable" | "permissions">
>;
