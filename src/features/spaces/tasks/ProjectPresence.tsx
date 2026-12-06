import { ListRow, RowGroupSection, StateMark } from "@misty/ui";
import { AgentAvatar } from "@/features/agents";
import { useUserStore } from "@/features/account/core";
import { useTaskPeople } from "./TaskFace";
import { presenceFiles, useProjectPresence, type PresenceLine } from "./project_presence";

function lineOf(line: PresenceLine, person: string, mine: boolean) {
  const whose = mine ? "your" : `${person}'s`;
  const label = line.agent_name ? `${line.agent_name}, ${whose} agent` : mine ? "You" : person;
  const description =
    line.state === "waiting"
      ? `Waiting for ${mine ? "you" : person} on ${line.branch}`
      : line.files.length
        ? `Changing ${presenceFiles(line.files)} on ${line.branch}`
        : `Working on ${line.branch}`;
  return { label, description };
}

export function ProjectPresence({
  spaceId,
  projectId,
  onOpenBranch,
  className,
}: {
  spaceId: string;
  projectId: string;
  onOpenBranch?: (branch: string) => void;
  className?: string;
}) {
  const lines = useProjectPresence(projectId);
  const people = useTaskPeople(spaceId);
  const me = useUserStore((state) => state.me?.id ?? "");
  if (!lines.length) return null;
  return (
    <RowGroupSection title="Working now" count={lines.length} as="ul" className={className}>
      {lines.map((line) => {
        const mine = line.user_id === me;
        const person = people.members.find((member) => member.user_id === line.user_id)?.name ?? "Someone";
        const agent = people.agents.find((item) => item.id === line.agent_id);
        const { label, description } = lineOf(line, person, mine);
        return (
          <li key={`${line.user_id}/${line.branch}/${line.agent_id}`}>
            <ListRow
              label={label}
              description={description}
              leading={agent ? <AgentAvatar agent={agent} compact /> : undefined}
              state={{ kind: line.state, label: line.state === "waiting" ? "Waiting" : "Working" }}
              onOpen={onOpenBranch ? () => onOpenBranch(line.branch) : undefined}
            />
          </li>
        );
      })}
    </RowGroupSection>
  );
}

export function ProjectPresenceMark({ projectId }: { projectId: string }) {
  const lines = useProjectPresence(projectId);
  const me = useUserStore((state) => state.me?.id ?? "");
  const theirs = lines.filter((line) => line.user_id !== me);
  if (theirs.some((line) => line.state === "working")) return <StateMark kind="working" label="Someone is working" />;
  if (theirs.length) return <StateMark kind="waiting" label="Someone's agent is waiting" />;
  return null;
}
