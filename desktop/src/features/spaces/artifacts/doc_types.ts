import {
  BookOpen,
  ClipboardCheck,
  FileCode2,
  FileText,
  Footprints,
  Lightbulb,
  Map,
  Ticket,
  type LucideIcon,
} from "lucide-react";
import type { ArtifactDocType } from "./artifact_types";

export interface DocTypeMeta {
  type: ArtifactDocType;
  label: string;
  shortLabel: string;
  icon: LucideIcon;
  defaultTitle: string;
  starterMarkdown: string;
}

export const DOC_TYPE_LIST: readonly DocTypeMeta[] = [
  {
    type: "spec",
    label: "Specification",
    shortLabel: "Spec",
    icon: FileCode2,
    defaultTitle: "Untitled spec",
    starterMarkdown:
      "# Specification\n\n## Overview\n\n## Goals & Non-goals\n\n## Requirements\n\n## Open Questions\n",
  },
  {
    type: "ticket",
    label: "Ticket",
    shortLabel: "Ticket",
    icon: Ticket,
    defaultTitle: "Untitled ticket",
    starterMarkdown:
      "# Ticket\n\n## Summary\n\n## Acceptance Criteria\n- [ ] \n\n## Verification\n",
  },
  {
    type: "story",
    label: "User Story & Flows",
    shortLabel: "Story",
    icon: BookOpen,
    defaultTitle: "Untitled story",
    starterMarkdown:
      "# User Story\n\n## Persona & Goal\n\n## Happy Path\n\n## Edge Cases & Recovery\n",
  },
  {
    type: "review",
    label: "Review",
    shortLabel: "Review",
    icon: ClipboardCheck,
    defaultTitle: "Untitled review",
    starterMarkdown: "# Review\n\n## Verdict\n\n## Findings\n\n## Suggested Follow-ups\n",
  },
  {
    type: "walkthrough",
    label: "Walkthrough",
    shortLabel: "Walkthrough",
    icon: Footprints,
    defaultTitle: "Untitled walkthrough",
    starterMarkdown:
      "# Guided Walkthrough\n\n## What Changed\n\n## Step-by-Step Tour\n\n## How to Test\n",
  },
  {
    type: "brief",
    label: "Project Brief",
    shortLabel: "Brief",
    icon: Lightbulb,
    defaultTitle: "Untitled brief",
    starterMarkdown: "# Project Brief\n\n## Problem\n\n## Target Users\n\n## Success Criteria\n",
  },
  {
    type: "plan",
    label: "Technical Plan",
    shortLabel: "Tech Plan",
    icon: Map,
    defaultTitle: "Untitled tech plan",
    starterMarkdown:
      "# Technical Plan\n\n## Architecture\n\n## Data & API Changes\n\n## Rollout & Risks\n",
  },
];

export const DOC_TYPE_MAP: Record<string, DocTypeMeta> = Object.fromEntries(
  DOC_TYPE_LIST.map((entry) => [entry.type, entry]),
);

export function docTypeMeta(docType: string | undefined): DocTypeMeta | null {
  if (!docType) return null;
  return DOC_TYPE_MAP[docType.toLowerCase()] ?? null;
}

export const defaultDocIcon: LucideIcon = FileText;
