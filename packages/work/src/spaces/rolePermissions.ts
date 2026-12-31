import type { SpacePermission } from "./roleTypes";

export interface PermissionInfo {
  permission: SpacePermission;
  label: string;
  line?: string;
}

export interface PermissionGroup {
  title: string;
  channel?: "text" | "voice";
  permissions: PermissionInfo[];
}

export const permissionGroups: PermissionGroup[] = [
  {
    title: "Space",
    permissions: [
      {
        permission: "administrator",
        label: "Administrator",
        line: "Every permission, in every channel, private ones too.",
      },
      { permission: "space.rename", label: "Edit the Space" },
      {
        permission: "roles.manage",
        label: "Manage roles",
        line: "Only roles below their own highest role.",
      },
      { permission: "channels.manage", label: "Manage channels" },
      { permission: "channels.archive", label: "Archive channels" },
      { permission: "audit_log.view", label: "View audit log" },
      { permission: "analytics.view", label: "View Space insights" },
      { permission: "emoji.manage", label: "Manage custom emoji and stickers" },
      {
        permission: "agent_rules.manage",
        label: "Set what agents can do",
        line: "The rules for everyone's agents, page by page.",
      },
    ],
  },
  {
    title: "People",
    permissions: [
      { permission: "space.invite", label: "Invite people" },
      { permission: "members.remove", label: "Remove people" },
      { permission: "members.ban", label: "Ban people" },
      { permission: "members.timeout", label: "Time out people" },
      { permission: "direct.start", label: "Start direct chats" },
    ],
  },
  {
    title: "Messages",
    channel: "text",
    permissions: [
      { permission: "messages.read", label: "See channels" },
      { permission: "messages.write", label: "Send messages" },
      { permission: "threads.create", label: "Create threads" },
      { permission: "threads.private", label: "Create private threads" },
      { permission: "threads.manage", label: "Manage threads" },
      { permission: "attachments.upload", label: "Attach files" },
      { permission: "messages.react", label: "Add reactions" },
      { permission: "messages.pin", label: "Pin messages" },
      {
        permission: "messages.mention_everyone",
        label: "Mention @everyone, @channel and @here",
      },
      { permission: "messages.manage", label: "Delete others' messages" },
      { permission: "polls.manage", label: "Close or delete others' polls" },
    ],
  },
  {
    title: "Voice",
    channel: "voice",
    permissions: [
      { permission: "voice.connect", label: "Join calls" },
      { permission: "voice.speak", label: "Speak" },
      { permission: "voice.video", label: "Turn on the camera" },
      { permission: "voice.screen", label: "Share the screen" },
      { permission: "voice.mute", label: "Mute others" },
      { permission: "voice.move", label: "Move people between voice channels" },
      { permission: "voice.deafen", label: "Deafen others" },
    ],
  },
  {
    title: "Teams and artifacts",
    permissions: [
      { permission: "teams.create", label: "Make teams" },
      { permission: "tasks.manage", label: "Manage others' tasks" },
      { permission: "artifacts.write", label: "Save artifacts" },
      { permission: "artifacts.manage", label: "Manage artifacts" },
    ],
  },
];

export function channelPermissionGroups(kind: "text" | "voice"): PermissionGroup[] {
  return permissionGroups.filter(
    (group) => group.channel === "text" || (group.channel !== undefined && group.channel === kind),
  );
}
