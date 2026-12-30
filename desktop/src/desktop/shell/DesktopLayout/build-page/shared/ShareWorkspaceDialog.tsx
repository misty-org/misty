import { useState } from "react";
import {
  AgentLogo,
  Button,
  ChoiceList,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ErrorState,
  Field,
  FieldError,
  Input,
  notify,
  OptionSelect,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Text,
} from "@misty/ui";
import { useSignedInEngines } from "@/features/agents";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import type { Space } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { hasChat, OFFERED_ENGINES } from "@misty/work/engines/engine_names";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import {
  readSteps,
  writeSteps,
  type SharedAccessScope,
  type SharedWorkspace,
} from "@misty/work/spaces/shared_workspaces";
import { useRepositoryRegistry } from "@/desktop/shell/DesktopLayout/build-page/repository_registry";
import { useSpaceWorkspaces } from "@/desktop/shell/DesktopLayout/build-page/workspaces/catalog";
import {
  pickWorkspaceFolder,
  useWorkspaceFolders,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_folder";
import { SetupStepsField } from "./SetupStepsField";
import { SharedTeamPicker } from "./SharedTeamPicker";
import type { ProjectToShare } from "./shared_actions";
import type { ShareSuggestion } from "./shared_native";
import { createSharedWorkspace, useShareableChats, useShareSuggestion } from "./share_workspace";

const anotherFolder = "folder";

/** Which project to share, for a new shared workspace that didn't start from one. */
function ProjectField({
  account,
  scope,
  space,
  project,
  onPick,
}: {
  account: string;
  scope: string;
  space: Space;
  project: ProjectToShare;
  onPick(project: ProjectToShare): void;
}) {
  const { items } = useSpaceWorkspaces(scope);
  const folders = useWorkspaceFolders(scope);
  const repositories = useRepositoryRegistry(scope);
  const known = [
    ...repositories
      .filter((item) => item.isGit && !item.hidden)
      .map((item) => ({ workspaceId: item.id, name: item.name, folder: item.path })),
    ...items.flatMap((item) => {
      const folder = folders?.[item.id];
      return item.archived || !folder ? [] : [{ workspaceId: item.id, name: item.name, folder }];
    }),
  ].filter((item) => !parseRemoteFolder(item.folder));
  const pick = async (value: string) => {
    if (value !== anotherFolder) {
      const picked = known.find((item) => item.workspaceId === value);
      if (picked) onPick(picked);
      return;
    }
    try {
      const folder = await pickWorkspaceFolder(
        account,
        space.id,
        () => true,
        "Choose the project to share",
      );
      if (folder) onPick({ folder: folder.path });
    } catch (error) {
      notify({ tone: "error", message: errorText(error) });
    }
  };
  return (
    <Field label="Project" hint={project.workspaceId ? undefined : project.folder}>
      <OptionSelect
        aria-label="Project"
        placeholder="Choose a project"
        value={project.workspaceId ?? (project.folder ? anotherFolder : "")}
        options={[
          ...known.map((item) => ({ value: item.workspaceId, label: item.name })),
          { value: anotherFolder, label: "Another folder" },
        ]}
        onValueChange={(value) => void pick(value)}
      />
    </Field>
  );
}

/** What the others get, filled in from the project and free to change. */
function ShareForm({
  account,
  scope,
  space,
  project,
  suggestion,
  onClose,
  onShared,
}: {
  account: string;
  scope: string;
  space: Space;
  project: ProjectToShare;
  suggestion: ShareSuggestion;
  onClose(): void;
  onShared(workspace: SharedWorkspace): void;
}) {
  const signedIn = useSignedInEngines();
  const chats = useShareableChats(account, scope, project.workspaceId);
  const [name, setName] = useState(project.name || suggestion.name);
  const [base, setBase] = useState(suggestion.baseBranch);
  const [setup, setSetup] = useState(() => writeSteps(suggestion.setup));
  const [engine, setEngine] = useState<string>();
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [accessScope, setAccessScope] = useState<SharedAccessScope>("space");
  const [teamIds, setTeamIds] = useState<readonly string[]>([]);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState("");
  const engines = OFFERED_ENGINES.filter(hasChat);
  const agent = engine ?? engines.find((id) => signedIn?.includes(id)) ?? engines[0]!;
  const steps = readSteps(setup);

  const toggleTeam = (id: string) =>
    setTeamIds((now) => (now.includes(id) ? now.filter((item) => item !== id) : [...now, id]));

  const share = async () => {
    setBusy(true);
    setProblem("");
    try {
      const workspace = await createSharedWorkspace({
        account,
        spaceId: space.id,
        name: name.trim(),
        repo_url: suggestion.repoUrl,
        base_branch: base,
        branch: suggestion.branch,
        setup: steps.steps,
        engine_id: agent,
        ...(accessScope === "restricted" ? { access_scope: accessScope, team_ids: teamIds } : {}),
        chats: chats.filter((chat) => picked.includes(chat.id)),
      });
      onShared(workspace);
    } catch (error) {
      setProblem(errorText(error));
      setBusy(false);
    }
  };

  const audience =
    accessScope === "restricted"
      ? teamIds.length
        ? teamIds.length === 1
          ? "Everyone in the chosen team"
          : `Everyone in the ${teamIds.length} chosen teams`
        : "People you invite"
      : `Everyone in ${space.name}`;

  return (
    <>
      <DialogBody className="grid content-start gap-5">
        <Field label="Name">
          <Input value={name} disabled={busy} onChange={(event) => setName(event.target.value)} />
        </Field>
        <RowGroup>
          <SettingsRow label="Starts from">
            <OptionSelect
              aria-label="Starts from"
              value={base}
              disabled={busy}
              options={[...new Set([suggestion.baseBranch, ...suggestion.branches])].map(
                (branch) => ({ value: branch, label: branch }),
              )}
              onValueChange={setBase}
            />
          </SettingsRow>
          <SettingsRow
            label="Shared branch"
            description={`Misty makes this branch. Every turn is pushed to it, and never to ${base}.`}
          >
            <Text size="control" tone="muted" wrap>
              {suggestion.branch}
            </Text>
          </SettingsRow>
          <SettingsRow
            label="Agent"
            description="Everyone runs it on their own computer, signed in as themselves."
          >
            <OptionSelect
              aria-label="Agent"
              value={agent}
              disabled={busy}
              options={engines.map((id) => ({
                value: id,
                icon: <AgentLogo agent={id} />,
                label: engineDisplayName(id),
              }))}
              onValueChange={setEngine}
            />
          </SettingsRow>
        </RowGroup>
        <SharedTeamPicker
          spaceId={space.id}
          spaceName={space.name}
          scope={accessScope}
          selectedTeamIds={teamIds}
          disabled={busy}
          onScopeChange={setAccessScope}
          onToggleTeam={toggleTeam}
        />
        <SetupStepsField value={setup} onChange={setSetup} />
        <div className="grid gap-2">
          <Text size="control" weight="medium">
            Chats to include
          </Text>
          {chats.length ? (
            <ChoiceList
              multiple
              label="Chats to include"
              disabled={busy}
              options={chats.map((chat) => ({
                value: chat.id,
                label: chat.title,
                description: chat.about,
              }))}
              selected={picked}
              onSelect={(id) =>
                setPicked((now) =>
                  now.includes(id) ? now.filter((item) => item !== id) : [...now, id],
                )
              }
            />
          ) : null}
          <Text size="meta" tone="muted" wrap>
            {picked.length
              ? `${audience} can read every message, reply and step of ${
                  picked.length === 1 ? "this chat" : `these ${picked.length} chats`
                }, from the first one. They get a copy, so your own chat stays private from here on.`
              : `Nobody sees your earlier chats. ${audience} can read what is written in the shared workspace from now on.`}
          </Text>
        </div>
        {suggestion.canPush ? null : (
          <FieldError
            message={
              suggestion.pushProblem ||
              "You can’t push to this project’s remote, so it can’t be shared from here."
            }
          />
        )}
        <FieldError message={problem} />
      </DialogBody>
      <DialogFooter>
        <Button variant="secondary" disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button
          variant="primary"
          disabled={busy || !suggestion.canPush || !name.trim() || Boolean(steps.wrong)}
          onClick={() => void share()}
        >
          Share
        </Button>
      </DialogFooter>
    </>
  );
}

/** Turns a project into a workspace that the whole Space can work in. */
export function ShareWorkspaceDialog({
  account,
  scope,
  space,
  start,
  onClose,
  onShared,
}: {
  account: string;
  scope: string;
  space: Space;
  /** The workspace it was opened from, if any. */
  start: ProjectToShare;
  onClose(): void;
  onShared(workspace: SharedWorkspace): void;
}) {
  const [project, setProject] = useState(start);
  const { suggestion, problem, again } = useShareSuggestion(project.folder);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {start.folder ? `Share “${start.name}”` : "New shared workspace"}
          </DialogTitle>
          <DialogDescription>
            {`People in ${space.name} can join and take turns with an agent. Each message runs on its sender’s own computer.`}
          </DialogDescription>
        </DialogHeader>
        {start.folder ? null : (
          <ProjectField
            account={account}
            scope={scope}
            space={space}
            project={project}
            onPick={setProject}
          />
        )}
        {problem ? (
          <ErrorState
            inline
            title={problem.title}
            line={problem.line}
            action={problem.final ? undefined : { label: "Try again", onClick: again }}
          />
        ) : suggestion ? (
          <ShareForm
            key={project.folder}
            account={account}
            scope={scope}
            space={space}
            project={project}
            suggestion={suggestion}
            onClose={onClose}
            onShared={onShared}
          />
        ) : project.folder ? (
          <PaneLoading inline label="Reading the project" />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
