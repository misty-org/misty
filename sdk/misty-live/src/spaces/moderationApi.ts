import type { MessageSpan, SpaceMessageArtifact } from "./messageTypes";
import type { SpaceRequest } from "@misty/core/request";

export type ReportReason =
  | "spam"
  | "harassment"
  | "hate"
  | "sexual"
  | "violence"
  | "self_harm"
  | "illegal"
  | "other";

export const reportReasonChoices: ReadonlyArray<{ value: ReportReason; label: string }> = [
  { value: "spam", label: "Spam" },
  { value: "harassment", label: "Harassment" },
  { value: "hate", label: "Hate speech" },
  { value: "sexual", label: "Sexual content" },
  { value: "violence", label: "Violence" },
  { value: "self_harm", label: "Self-harm" },
  { value: "illegal", label: "Illegal content" },
  { value: "other", label: "Other" },
];

interface FiledReport {
  id: string;
  space_id: string;
  message_id?: string;
  reported_user_id: string;
  reason: ReportReason;
  note: string;
  seen_by: string;
  created_at: string;
}

export interface SpaceReport {
  seq: number;
  id: string;
  space_id: string;
  conversation_id?: string;
  message_id?: string;
  message?: {
    content: MessageSpan[];
    artifacts: SpaceMessageArtifact[];
    created_at: string;
    edited_at?: string;
  };
  files: Array<{ id: string; display_name: string; mime_type: string; size_bytes: number }>;
  reported: { user_id: string; username: string };
  reason: ReportReason;
  note: string;
  status: "open" | "actioned" | "dismissed";
  settled_by?: string;
  settled_by_user_id?: string;
  settled_at?: string;
  created_at: string;
}

export interface AuditLogEntry {
  id: number;
  event_type: string;
  category: string;
  actor_user_id?: string;
  actor_name: string;
  entity_id?: string;
  summary: string;
  created_at: string;
}

export interface SpaceBan {
  space_id: string;
  user_id: string;
  username: string;
  avatar_version: number;
  banned_by_user_id?: string;
  banned_by_name?: string;
  reason: string;
  created_at: string;
}

export type AutoModTriggerKind = "blocked_words" | "mention_limit" | "spam_burst";

export interface SpaceAutoModRule {
  id: string;
  space_id: string;
  name: string;
  enabled: boolean;
  trigger_kind: AutoModTriggerKind;
  keywords: string[];
  mention_limit: number;
  spam_count: number;
  spam_window_seconds: number;
  check_profiles: boolean;
  action_block: boolean;
  action_alert_conversation_id?: string;
  action_timeout_seconds: number;
  created_at: string;
  updated_at: string;
}

export interface SpaceAutoModRuleInput {
  name: string;
  enabled?: boolean;
  trigger_kind: AutoModTriggerKind;
  keywords?: string[];
  mention_limit?: number;
  spam_count?: number;
  spam_window_seconds?: number;
  check_profiles?: boolean;
  action_block?: boolean;
  action_alert_conversation_id?: string;
  action_timeout_seconds?: number;
}

export function createSpaceModerationAPI(request: SpaceRequest) {
  return {
    createReport: (
      spaceId: string,
      input: {
        message_id?: string;
        user_id?: string;
        conversation_id?: string;
        reason: ReportReason;
        note?: string;
      },
    ) =>
      request<{ report: FiledReport; created: boolean }>(
        `/spaces/${encodeURIComponent(spaceId)}/reports`,
        { method: "POST", body: JSON.stringify(input) },
      ),
    reports: (
      spaceId: string,
      options: { status?: "open" | "settled" | "all"; before?: number; limit?: number } = {},
    ) => {
      const qs = new URLSearchParams();
      if (options.status) qs.set("status", options.status);
      if (options.before) qs.set("before", String(options.before));
      if (options.limit) qs.set("limit", String(options.limit));
      const suffix = qs.toString() ? `?${qs.toString()}` : "";
      return request<{ reports: SpaceReport[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/reports${suffix}`,
      ).then((res) => res.reports ?? []);
    },
    settleReport: (spaceId: string, reportId: string, status: "actioned" | "dismissed") =>
      request<{ report: SpaceReport }>(
        `/spaces/${encodeURIComponent(spaceId)}/reports/${encodeURIComponent(reportId)}`,
        { method: "PATCH", body: JSON.stringify({ status }) },
      ).then((res) => res.report),
    auditLog: (
      spaceId: string,
      options: {
        actor_user_id?: string;
        category?: string;
        action?: string;
        before?: number;
        limit?: number;
      } = {},
    ) => {
      const qs = new URLSearchParams();
      if (options.actor_user_id) qs.set("actor_user_id", options.actor_user_id);
      if (options.category) qs.set("category", options.category);
      if (options.action) qs.set("action", options.action);
      if (options.before) qs.set("before", String(options.before));
      if (options.limit) qs.set("limit", String(options.limit));
      const suffix = qs.toString() ? `?${qs.toString()}` : "";
      return request<{ entries: AuditLogEntry[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/audit-log${suffix}`,
      ).then((res) => res.entries ?? []);
    },
    bans: (spaceId: string) =>
      request<{ bans: SpaceBan[] }>(`/spaces/${encodeURIComponent(spaceId)}/bans`).then(
        (res) => res.bans ?? [],
      ),
    banMember: (
      spaceId: string,
      input: { user_id: string; reason?: string; delete_message_hours?: 0 | 1 | 24 | 168 },
    ) =>
      request<{ ban: SpaceBan; deleted_messages: number }>(
        `/spaces/${encodeURIComponent(spaceId)}/bans`,
        { method: "POST", body: JSON.stringify(input) },
      ),
    unbanMember: (spaceId: string, userId: string) =>
      request<void>(`/spaces/${encodeURIComponent(spaceId)}/bans/${encodeURIComponent(userId)}`, {
        method: "DELETE",
      }),
    setMemberTimeout: (
      spaceId: string,
      userId: string,
      input: { duration_seconds: number; reason?: string },
    ) =>
      request<{ user_id: string; timed_out_until?: string | null }>(
        `/spaces/${encodeURIComponent(spaceId)}/members/${encodeURIComponent(userId)}/timeout`,
        { method: "PUT", body: JSON.stringify(input) },
      ),
    bulkDeleteMessages: (
      spaceId: string,
      input: { conversation_id?: string; message_ids: string[] },
    ) =>
      request<{ deleted_ids: string[]; count: number }>(
        `/spaces/${encodeURIComponent(spaceId)}/messages/bulk-delete`,
        { method: "POST", body: JSON.stringify(input) },
      ),
    autoModRules: (spaceId: string) =>
      request<{ rules: SpaceAutoModRule[] }>(
        `/spaces/${encodeURIComponent(spaceId)}/automod-rules`,
      ).then((res) => res.rules ?? []),
    createAutoModRule: (spaceId: string, input: SpaceAutoModRuleInput) =>
      request<{ rule: SpaceAutoModRule }>(`/spaces/${encodeURIComponent(spaceId)}/automod-rules`, {
        method: "POST",
        body: JSON.stringify(input),
      }).then((res) => res.rule),
    updateAutoModRule: (spaceId: string, ruleId: string, input: SpaceAutoModRuleInput) =>
      request<{ rule: SpaceAutoModRule }>(
        `/spaces/${encodeURIComponent(spaceId)}/automod-rules/${encodeURIComponent(ruleId)}`,
        { method: "PATCH", body: JSON.stringify(input) },
      ).then((res) => res.rule),
    deleteAutoModRule: (spaceId: string, ruleId: string) =>
      request<void>(
        `/spaces/${encodeURIComponent(spaceId)}/automod-rules/${encodeURIComponent(ruleId)}`,
        { method: "DELETE" },
      ),
  };
}
