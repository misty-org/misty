import { FolderGit2, GitBranch } from "lucide-react";
import { ActivityPanel, ActivityRow, ActivitySection, OverflowFadeText } from "@misty-ui/desktop";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { PlaceRules } from "@features/spaces/permissions";
import type {
  SharedMember,
  SharedTurn,
  SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import { SharedFace } from "./SharedFaces";
import { byPresence, useSpacePeople } from "./sharedPeople";

/** A remote as people write it, without how it is reached or who signs in to it. */
export const remoteName = (url: string) =>
  url
    .replace(/^\w+:\/\//, "")
    .replace(/^[^@/]*@/, "")
    .replace(/\.git\/?$/, "");

/** What one person's computer is doing here, in a few words. */
export function memberLine(member: SharedMember, running: SharedTurn | undefined) {
  if (running?.user_id === member.user_id)
    return member.device_name ? `Running on ${member.device_name}` : "Running";
  if (!member.ready) return "Still joining";
  return member.online ? "Online" : "Offline";
}

/** Who is in a shared workspace and what it works on, in the chat's Activity. */
export function SharedActivity({
  workspace,
  running,
}: {
  workspace: SharedWorkspace;
  running: SharedTurn | undefined;
}) {
  const { nameOf } = useSpacePeople(workspace.space_id);
  return (
    <ActivityPanel>
      <ActivitySection title="People">
        {workspace.members.length ? (
          byPresence(workspace.members, workspace.online).map((member) => (
            <ActivityRow
              key={member.user_id}
              leading={
                <SharedFace spaceId={workspace.space_id} userId={member.user_id} size="glyph" />
              }
              label={nameOf(member.user_id)}
              value={<OverflowFadeText>{memberLine(member, running)}</OverflowFadeText>}
            />
          ))
        ) : (
          <ActivityRow label="Nobody joined yet" />
        )}
      </ActivitySection>
      <ActivitySection title="Project" subject={engineDisplayName(workspace.engine_id)}>
        <ActivityRow icon={FolderGit2} label={remoteName(workspace.repo_url)} />
        <ActivityRow icon={GitBranch} label={workspace.branch} />
      </ActivitySection>
      <PlaceRules spaceId={workspace.space_id} kind="workspace" placeId={workspace.id} />
    </ActivityPanel>
  );
}
