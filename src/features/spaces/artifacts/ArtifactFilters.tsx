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
  updated,
  setUpdated,
  kindOptions,
  agentOptions,
  projectOptions,
  names,
}: {
  filtered: boolean;
  kindFilter: string[];
  setKindFilter(value: string[]): void;
  agent: string;
  setAgent(value: string): void;
  project: string;
  setProject(value: string): void;
  updated: string;
  setUpdated(value: string): void;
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
        setKindFilter([]);
        setAgent(ALL);
        setProject(ALL);
        setUpdated(ALL);
      }}
      groups={[
        {
          label: "Type",
          value: ALL,
          picked: kindFilter,
          defaultValue: ALL,
          onChange: () => setKindFilter([]),
          onToggle: (kind, on) =>
            setKindFilter(
              kind === ALL ? [] : on ? [...kindFilter, kind] : kindFilter.filter((k) => k !== kind),
            ),
          options: [
            { value: ALL, label: "All types" },
            ...kindOptions.map((k) => ({
              value: k,
              label: ARTIFACT_VISUAL_LABELS[k],
            })),
          ],
        },
        {
          label: "Updated",
          value: updated,
          defaultValue: ALL,
          onChange: setUpdated,
          options: [
            { value: ALL, label: "Any time" },
            { value: "today", label: "Today" },
            { value: "week", label: "Last 7 days" },
            { value: "month", label: "Last 30 days" },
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
