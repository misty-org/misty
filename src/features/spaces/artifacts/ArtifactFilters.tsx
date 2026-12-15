import { ArrowDownAZ, ArrowDownWideNarrow, CalendarClock, Layers } from "lucide-react";
import { CollectionFilterMenu } from "@misty/ui";
import type { ArtifactNames } from "./ArtifactDetails";
import { ARTIFACT_VISUAL_LABELS, type ArtifactVisualKind } from "./artifact_kinds";

export const sortOptions = [
  {
    value: "updated",
    label: "Last updated",
    icon: CalendarClock,
    directions: ["Newest first", "Oldest first"],
  },
  { value: "name", label: "Name", icon: ArrowDownAZ, directions: ["A to Z", "Z to A"] },
  { value: "type", label: "Type", icon: Layers, directions: ["A to Z", "Z to A"] },
  {
    value: "size",
    label: "Size",
    icon: ArrowDownWideNarrow,
    directions: ["Largest first", "Smallest first"],
  },
] as const;

export const ALL = "all";

export function ArtifactFilters({
  filtered,
  kindFilter,
  setKindFilter,
  agent,
  setAgent,
  project,
  setProject,
  kindOptions,
  agentOptions,
  projectOptions,
  names,
}: {
  filtered: boolean;
  kindFilter: string;
  setKindFilter(value: string): void;
  agent: string;
  setAgent(value: string): void;
  project: string;
  setProject(value: string): void;
  kindOptions: ArtifactVisualKind[];
  agentOptions: string[];
  projectOptions: string[];
  names: ArtifactNames;
}) {
  return (
    <CollectionFilterMenu
      label="Filter artifacts"
      active={filtered}
      onReset={() => {
        setKindFilter(ALL);
        setAgent(ALL);
        setProject(ALL);
      }}
      groups={[
        {
          label: "Type",
          value: kindFilter,
          defaultValue: ALL,
          onChange: setKindFilter,
          options: [
            { value: ALL, label: "All types" },
            ...kindOptions.map((k) => ({
              value: k,
              label: ARTIFACT_VISUAL_LABELS[k],
            })),
          ],
        },
        {
          label: "Agent",
          value: agent,
          defaultValue: ALL,
          onChange: setAgent,
          options: [
            { value: ALL, label: "Every agent" },
            ...agentOptions.map((id) => ({
              value: id,
              label: names.agent(id) || "An agent",
            })),
          ],
        },
        ...(projectOptions.length || project !== ALL
          ? [
              {
                label: "Project",
                value: project,
                defaultValue: ALL,
                onChange: setProject,
                options: [
                  { value: ALL, label: "Every project" },
                  ...projectOptions.map((id) => ({
                    value: id,
                    label: names.project(id) || "A project",
                  })),
                ],
              },
            ]
          : []),
      ]}
    />
  );
}
