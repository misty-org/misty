import { FolderKanban, Box, Layers, RefreshCw, Tag, type LucideIcon } from "lucide-react";
import { itemToneClass, projectIcons, tagToneItem } from "@misty-ui/desktop";
import type { SavedView, SpaceProject } from "@misty/core/tasks/projectTypes";
import type { TeamSetup } from "@misty/core/tasks/taskTypes";

export { Box as ProjectIcon, Layers as ViewIcon, RefreshCw as CycleIcon, Tag as LabelIcon };

/** An icon in the color its team, project or view was given, or in the text around it. */
export function ToneIcon({ icon: Icon, tone = 0 }: { icon: LucideIcon; tone?: number }) {
  const item = tagToneItem(tone);
  return <Icon aria-hidden="true" className={item ? itemToneClass(item) : undefined} />;
}

export const iconNamed = (name: string | undefined, fallback: LucideIcon): LucideIcon =>
  (name ? projectIcons[name] : undefined) ?? fallback;

export function TeamMark({ setups, teamId }: { setups: readonly TeamSetup[]; teamId: string }) {
  const setup = setups.find((item) => item.team_id === teamId);
  return <ToneIcon icon={iconNamed(setup?.icon, FolderKanban)} tone={setup?.tone} />;
}

export const ProjectMark = ({ project }: { project?: Pick<SpaceProject, "icon" | "tone"> }) => (
  <ToneIcon icon={iconNamed(project?.icon, Box)} tone={project?.tone} />
);

export const ViewMark = ({ view }: { view: Pick<SavedView, "icon" | "tone"> }) => (
  <ToneIcon icon={iconNamed(view.icon, Layers)} tone={view.tone} />
);
