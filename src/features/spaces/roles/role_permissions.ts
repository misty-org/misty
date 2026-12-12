import type { SpacePermission } from "@/features/spaces/api/dto/entities";

export interface PermissionInfo {
  permission: SpacePermission;
  label: string;
  line?: string;
}

export interface PermissionGroup {
  title: string;
  channel?: "text" | "voice" | "agent";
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
    ],
  },
  {
    title: "People",
    permissions: [
      { permission: "space.invite", label: "Invite people" },
      { permission: "members.remove", label: "Remove people" },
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
      { permission: "attachments.upload", label: "Attach files" },
      { permission: "messages.react", label: "Add reactions" },
      { permission: "messages.pin", label: "Pin messages" },
      { permission: "messages.manage", label: "Delete others' messages" },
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
    ],
  },
  {
    title: "Agents",
    permissions: [
      { permission: "ask.run", label: "Mention agents in channels" },
      { permission: "agents.make", label: "Make agents" },
      { permission: "channels.create_single", label: "Create single agent channels" },
    ],
  },
  {
    title: "Agent actions",
    channel: "agent",
    permissions: [{ permission: "agents.approve", label: "Approve agent actions" }],
  },
  {
    title: "Projects and artifacts",
    permissions: [
      { permission: "projects.create", label: "Make Projects" },
      { permission: "tasks.manage", label: "Manage others' tasks" },
      { permission: "artifacts.write", label: "Save artifacts" },
      { permission: "artifacts.manage", label: "Manage artifacts" },
    ],
  },
];

export const permissionLabel = (permission: SpacePermission) =>
  permissionGroups
    .flatMap((group) => group.permissions)
    .find((info) => info.permission === permission)?.label ?? permission;

export function channelPermissionGroups(kind: "text" | "voice" | "agent"): PermissionGroup[] {
  return permissionGroups.filter(
    (group) => group.channel === "text" || (group.channel !== undefined && group.channel === kind),
  );
}
