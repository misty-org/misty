import { invoke } from "@/native/invoke";

export interface SnapshotHead {
  title: string;
  agent_id: string;
  agent_name: string;
  branch: string;
  shared_by: string;
  messages: number;
}

export interface SnapshotMessage {
  role: "person" | "agent";
  text: string;
  at: string;
  steps: string[];
}

export interface SnapshotPreview {
  token: string;
  project_id: string;
  head: SnapshotHead;
  messages: SnapshotMessage[];
}

export interface SnapshotSummary extends SnapshotHead {
  id: string;
  author_user_id: string;
  created_at: string;
  mine: boolean;
}

export interface SnapshotView extends SnapshotSummary {
  body: { messages: SnapshotMessage[] };
}

export const snapshotsAPI = {
  preview(conversation: string, agentName: string) {
    return invoke<SnapshotPreview>("project_snapshot_preview", { conversation, agentName });
  },
  share(token: string) {
    return invoke<string>("project_snapshot_share", { token });
  },
  list(projectId: string) {
    return invoke<SnapshotSummary[]>("project_snapshots_list", { projectId });
  },
  get(projectId: string, snapshotId: string) {
    return invoke<SnapshotView>("project_snapshot_get", { projectId, snapshotId });
  },
  remove(projectId: string, snapshotId: string) {
    return invoke<void>("project_snapshot_delete", { projectId, snapshotId });
  },
};
