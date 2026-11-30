import { useState } from "react";
import {
  Button,
  ChannelMessage,
  SectionHeading,
  Text,
  Textarea,
  notify,
  taskStatusName,
  type TaskStatus,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents";
import { tasksApi } from "./tasks_api";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import type { SpaceTask, TaskActivity, TaskComment, TaskDetail, TaskLabel } from "./task_types";

const timeFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const fullFormat = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

function who(people: TaskPeople, userId?: string, agentId?: string, github?: string) {
  if (agentId) return people.agents.find((agent) => agent.id === agentId)?.name ?? "An agent";
  if (userId) return people.members.find((member) => member.user_id === userId)?.name ?? "Someone";
  return github ? `${github} on GitHub` : "Someone";
}

function said(entry: TaskActivity, people: TaskPeople, labels: TaskLabel[]): string {
  const data = entry.data ?? {};
  const to = typeof data.to === "string" ? data.to : "";
  switch (entry.kind) {
    case "created":
      return "made this";
    case "status":
      return typeof data.by_pr === "number"
        ? `moved it to ${taskStatusName(to as TaskStatus)} with #${data.by_pr}`
        : `moved it to ${taskStatusName(to as TaskStatus)}`;
    case "priority":
      return `set the priority to ${to}`;
    case "title":
      return "renamed it";
    case "description":
      return "changed the description";
    case "assignee": {
      const user = typeof data.user_id === "string" ? data.user_id : "";
      const agent = typeof data.agent_id === "string" ? data.agent_id : "";
      return user || agent
        ? `gave it to ${who(people, user, agent)}`
        : "took it off whoever had it";
    }
    case "labels": {
      const names = (Array.isArray(data.to) ? data.to : [])
        .map((id) => labels.find((label) => label.id === id)?.name)
        .filter(Boolean);
      return names.length ? `labeled it ${names.join(", ")}` : "took its labels off";
    }
    case "due":
      return to ? `set it due ${to}` : "took its due date off";
    case "parent":
      return to ? "made it a subtask" : "made it a task of its own";
    case "pr_linked":
      return `linked #${data.number}`;
    case "pr_merged":
      return `merged #${data.number}`;
    case "pr_closed":
      return `closed #${data.number}`;
    case "pr_open":
      return `reopened #${data.number}`;
    case "archived":
      return "archived it";
    case "restored":
      return "brought it back";
    default:
      return "changed it";
  }
}

type Item = { at: string; activity?: TaskActivity; comment?: TaskComment };

export function TaskConversation({
  spaceId,
  task,
  detail,
  people,
  labels,
  onPosted,
}: {
  spaceId: string;
  task: SpaceTask;
  detail: TaskDetail;
  people: TaskPeople;
  labels: TaskLabel[];
  onPosted(): void;
}) {
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const items: Item[] = [
    ...detail.activity.map((activity) => ({ at: activity.created_at, activity })),
    ...detail.comments.map((comment) => ({ at: comment.created_at, comment })),
  ].sort((a, b) => a.at.localeCompare(b.at));

  const send = async () => {
    const body = draft.trim();
    if (!body || sending) return;
    setSending(true);
    try {
      await tasksApi.comment(spaceId, task.id, body);
      setDraft("");
      onPosted();
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Your comment didn't post.",
        tone: "error",
      });
    } finally {
      setSending(false);
    }
  };

  return (
    <section className="flex flex-col gap-1" aria-label="Activity">
      <SectionHeading title="Activity" kind="label" />
      <div className="flex flex-col">
        {items.map((item) =>
          item.comment ? (
            <ChannelMessage
              key={item.comment.id}
              avatar={
                <PersonOrAgentFace
                  userId={item.comment.author_user_id}
                  agentId={item.comment.author_agent_id}
                  people={people}
                  size="sm"
                />
              }
              name={who(people, item.comment.author_user_id, item.comment.author_agent_id)}
              time={timeFormat.format(new Date(item.comment.created_at))}
              timeFull={fullFormat.format(new Date(item.comment.created_at))}
              dateTime={item.comment.created_at}
            >
              <MistyMarkdown>{item.comment.body}</MistyMarkdown>
            </ChannelMessage>
          ) : item.activity ? (
            <div key={`a${item.activity.id}`} className="flex min-h-7 items-center gap-2 px-2">
              <Text size="meta" tone="muted" className="min-w-0 flex-1">
                {`${who(people, item.activity.actor_user_id, item.activity.actor_agent_id, item.activity.actor_github)} ${said(item.activity, people, labels)}`}
              </Text>
              <Text size="meta" tone="muted" className="shrink-0">
                {timeFormat.format(new Date(item.activity.created_at))}
              </Text>
            </div>
          ) : null,
        )}
      </div>
      <div className="flex flex-col gap-2 pt-2">
        <Textarea
          value={draft}
          rows={3}
          placeholder="Leave a comment"
          aria-label="Comment"
          onChange={(event) => setDraft(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              void send();
            }
          }}
        />
        <div className="flex justify-end">
          <Button
            variant="secondary"
            disabled={!draft.trim() || sending}
            onClick={() => void send()}
          >
            Comment
          </Button>
        </div>
      </div>
    </section>
  );
}
