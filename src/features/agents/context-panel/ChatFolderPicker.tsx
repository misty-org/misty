import { FolderOpen } from "lucide-react";
import { useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  Skeleton,
  useNotice,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { folderName } from "@/features/agents/engines/engines_api";
import { useAgentHomeSpace } from "@/features/agents/personal/AgentSpaceField";
import {
  useChatProjects,
  useSpaceChatProjects,
  type ChatProject,
} from "@/features/agents/projects/chat_projects";
import { ProjectCloneDialog } from "@/features/agents/projects/ProjectCloneDialog";
import {
  useChatFolder,
  useChatFolders,
  useProjectFolders,
} from "@/features/agents/shared-folders/chat_folder";
import { errorText } from "./project_api";

const scratchValue = "scratch";
const projectValue = "project:";

type PickerLook = "button" | "row" | "heading";

const pickerLook = (compact: boolean, heading: boolean): PickerLook =>
  heading ? "heading" : compact ? "row" : "button";

function FolderMenu(props: {
  label: string;
  current: string;
  scratch: boolean;
  look: PickerLook;
  spaceId?: string;
  projectId?: string;
  projectRepo?: string;
  onProject?(project: ChatProject): Promise<unknown>;
  onPick(path: string): Promise<unknown>;
  onChoose(): Promise<unknown>;
}) {
  const projects = useProjectFolders();
  const spaceProjects = useSpaceChatProjects(props.spaceId);
  const [cloning, setCloning] = useState<ChatProject | null>(null);
  const [error, setError] = useState("");
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const report = (work: Promise<unknown>) =>
    void work.catch((reason) => setError(errorText(reason)));
  const paths = projects?.map((project) => project.path) ?? [];
  if (props.current && !paths.includes(props.current)) paths.unshift(props.current);
  const currentProject = props.projectId
    ? spaceProjects.find((project) => project.id === props.projectId)
    : undefined;
  const pickProject = (project: ChatProject) => {
    if (!props.onProject) return;
    if (project.clone) report(props.onProject(project));
    else setCloning(project);
  };
  const value = props.projectId
    ? currentProject?.name || props.projectRepo?.split("/").pop() || "Project"
    : props.current
      ? folderName(props.current)
      : props.scratch
        ? "Scratch"
        : "No project";
  return (
    <DropdownMenu
      onOpenChange={(open) => {
        if (!open) return;
        void useChatFolders
          .getState()
          .loadProjects()
          .catch(() => undefined);
        if (props.spaceId)
          void useChatProjects
            .getState()
            .load(props.spaceId)
            .catch(() => undefined);
      }}
    >
      <MenuTrigger
        label={props.label}
        value={value}
        plain={props.look === "row"}
        size={props.look === "heading" ? "sm" : undefined}
      />
      <DropdownMenuContent align="start" width="xl">
        {props.onProject && spaceProjects.length ? (
          <>
            <MenuRadioGroup
              value={props.projectId ? `${projectValue}${props.projectId}` : ""}
              onValueChange={(next) => {
                const project = spaceProjects.find((each) => `${projectValue}${each.id}` === next);
                if (project && project.id !== props.projectId) pickProject(project);
              }}
            >
              {spaceProjects.map((project) => (
                <MenuRadioItem
                  key={project.id}
                  value={`${projectValue}${project.id}`}
                  label={project.name}
                />
              ))}
            </MenuRadioGroup>
            <MenuSeparator />
          </>
        ) : null}
        {props.scratch || paths.length ? (
          <>
            <MenuRadioGroup
              value={props.projectId ? "" : props.current || scratchValue}
              onValueChange={(next) => {
                const path = next === scratchValue ? "" : next;
                if (path !== props.current) report(props.onPick(path));
              }}
            >
              {props.scratch ? <MenuRadioItem value={scratchValue} label="Scratch" /> : null}
              {paths.map((path) => (
                <MenuRadioItem key={path} value={path} label={folderName(path)} />
              ))}
            </MenuRadioGroup>
            <MenuSeparator />
          </>
        ) : null}
        <MenuItem
          icon={FolderOpen}
          label="Choose a folder…"
          onSelect={() => report(props.onChoose())}
        />
      </DropdownMenuContent>
      {cloning ? (
        <ProjectCloneDialog
          key={cloning.id}
          project={cloning}
          onClose={() => setCloning(null)}
          onCloned={(project) => {
            setCloning(null);
            if (props.onProject) report(props.onProject(project));
          }}
        />
      ) : null}
    </DropdownMenu>
  );
}

export function ChatFolderPicker({
  conversationId,
  agent,
  compact = false,
  heading = false,
}: {
  conversationId: string | undefined;
  agent?: AgentProfile;
  compact?: boolean;
  heading?: boolean;
}) {
  const { folder, kind, project, loaded, failed } = useChatFolder(conversationId);
  const home = useAgentHomeSpace(agent);
  if (!loaded && !failed)
    return (
      <Skeleton
        className={compact ? "h-3 w-20" : heading ? "h-6 w-28 rounded-md" : "h-8 w-36 rounded-md"}
      />
    );
  const store = useChatFolders.getState;
  return (
    <FolderMenu
      label="Chat folder"
      current={kind === "project" ? folder : ""}
      scratch
      look={pickerLook(compact, heading)}
      spaceId={home?.space ? home.id : undefined}
      projectId={kind === "repo" ? project?.projectId : undefined}
      projectRepo={project?.repo}
      onProject={(picked) =>
        store().useProject(conversationId, {
          spaceId: picked.spaceId,
          projectId: picked.id,
          repo: picked.repo,
          key: picked.key,
          name: picked.name,
        })
      }
      onPick={(path) =>
        path ? store().use(conversationId, path) : store().scratch(conversationId)
      }
      onChoose={() => store().choose(conversationId)}
    />
  );
}

export function ProjectPicker({
  value,
  onPick,
  compact = false,
  heading = false,
}: {
  value: string;
  onPick(path: string): void;
  compact?: boolean;
  heading?: boolean;
}) {
  return (
    <FolderMenu
      label="Project folder"
      current={value}
      scratch={false}
      look={pickerLook(compact, heading)}
      onPick={async (path) => {
        if (path) onPick(path);
      }}
      onChoose={async () => {
        const path = await useChatFolders.getState().addProject();
        if (path) onPick(path);
      }}
    />
  );
}
