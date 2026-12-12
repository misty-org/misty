export interface SpaceRoleDef {
  id: string;
  space_id: string;
  name: string;
  color: string;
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
  | "channels.create_single"
  | "direct.start"
  | "agents.approve"
  | "messages.manage"
  | "members.remove"
  | "space.invite"
  | "space.rename"
  | "messages.read"
  | "messages.write"
  | "messages.react"
  | "messages.pin"
  | "threads.create"
  | "attachments.upload"
  | "voice.connect"
  | "voice.speak"
  | "voice.video"
  | "voice.screen"
  | "voice.mute"
  | "storage.view_own_usage"
  | "ask.run"
  | "artifacts.write"
  | "artifacts.manage"
  | "tasks.manage"
  | "projects.create"
  | "agents.make"
  | "space.leave"
  | "space.transfer"
  | "space.delete";

export const channelPermissions = [
  "messages.read",
  "messages.write",
  "threads.create",
  "attachments.upload",
  "messages.react",
  "messages.pin",
  "messages.manage",
  "voice.connect",
  "voice.speak",
  "voice.video",
  "voice.screen",
  "voice.mute",
  "agents.approve",
] as const satisfies readonly SpacePermission[];

export type RoleInput = Partial<
  Pick<SpaceRoleDef, "name" | "color" | "hoist" | "mentionable" | "permissions">
>;
