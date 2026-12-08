export interface SidebarChat {
  id: string;
  title: string;
  updatedAt: string;
  agentId?: string;
  dm?: boolean;
  threadOf?: string;
  side?: boolean;
  place?: "tutor";
  archivedAt?: string;
  pinnedAt?: string;
  markedUnread?: boolean;
  lastReadAt?: string;
}
