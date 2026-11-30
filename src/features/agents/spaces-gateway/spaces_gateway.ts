import type { ComponentType } from "react";
import type { Misty } from "@misty/sdk";
import type { Awareness } from "y-protocols/awareness";
import type * as Y from "yjs";
import { createPort } from "@/shared/lib/seams";

export interface LiveNoteEditorProps {
  fragment: Y.XmlFragment;
  awareness: Awareness;
  user: { id: string; name: string; color: string };
  editable: boolean;
  seed?: string;
  onSeeded?(): void;
  label: string;
  onMarkdown(markdown: string): void;
  onFocusChange?(focused: boolean): void;
}

export type DocVisibility = "public" | "private";

export type PersonPlace = { spaceId: string; place: "studio" | "lab"; itemId?: string };

export interface SpaceArtifactFile {
  id: string;
  space_id: string;
  name: string;
  mime: string;
  size: number;
  current_version: number;
}

export type SpaceArtifactBytes = ArrayBuffer | Uint8Array | Blob;

export interface SpaceArtifactTags {
  agent_id?: string;
  thread_id?: string;
  project_id?: string;
  path?: string;
}

interface SpacesGateway {
  saveArtifact(
    spaceId: string,
    name: string,
    bytes: SpaceArtifactBytes,
    tags?: SpaceArtifactTags,
  ): Promise<SpaceArtifactFile>;
  saveFileAsArtifact(
    spaceId: string,
    path: string,
    name?: string,
    tags?: SpaceArtifactTags,
  ): Promise<SpaceArtifactFile>;
  artifactFile(spaceId: string, id: string): Promise<File>;
  attachmentContent(spaceId: string, attachmentId: string): Promise<Blob>;
  sharedWindowSpace(): { id: string; name: string } | undefined;
  otherMembers(spaceId: string): Promise<{ userId: string; name: string }[]>;
  sendHandoff(spaceId: string, userId: string, text: string): Promise<void>;
  windowSpace(): { id: string; name: string } | undefined;
  saveDoc(
    spaceId: string,
    docId: string | undefined,
    title: string,
    markdown: string,
  ): Promise<{ id: string }>;
  listDocs(spaceId: string): Promise<{ id: string; title: string; creatorId: string }[]>;
  readDoc(spaceId: string, docId: string): Promise<string>;

  me(): { userId: string; name: string } | undefined;
  createNotebookDoc(spaceId: string, title: string, markdown: string): Promise<{ id: string }>;
  deleteNotebookDoc(spaceId: string, docId: string): Promise<void>;
  createDoc(
    spaceId: string,
    title: string,
    markdown: string,
    visibility?: DocVisibility,
  ): Promise<{ id: string }>;
  setDocVisibility(spaceId: string, docId: string, visibility: DocVisibility): Promise<void>;
  docVisibility(spaceId: string, docId: string): Promise<DocVisibility | undefined>;
  VisibilityMenu: ComponentType<{
    label: string;
    visibility: DocVisibility | undefined;
    onChange(visibility: DocVisibility): void;
    className?: string;
  }>;
  notebookDocs(
    spaceId: string,
  ): Promise<{ id: string; title: string; creatorId: string; updatedAt?: string }[]>;
  memberName(spaceId: string, userId: string): string;
  memberPicture(spaceId: string, userId: string): Promise<string | null>;
  discussion(spaceId: string, title: string, known?: string): Promise<{ id: string }>;
  directMessages(
    spaceId: string,
    userId: string,
    limit?: number,
  ): Promise<{
    conversationId: string;
    messages: { id: string; mine: boolean; text: string; at: string }[];
  }>;
  sendDirectMessage(
    spaceId: string,
    userId: string,
    text: string,
  ): Promise<{ conversationId: string }>;
  askMembersAgent(
    spaceId: string,
    userId: string,
    agent: { id: string; name: string },
    text: string,
  ): Promise<void>;
  setPlace(place: PersonPlace | null): void;
  leavePlace(place: PersonPlace["place"], itemId?: string): void;
  NoteBodyEditor: ComponentType<LiveNoteEditorProps>;
  spaceRequest<T = void>(path: string, init?: RequestInit): Promise<T>;
  pageMisty(spaceId: string, page: "code" | "lab"): Promise<Misty>;
}

export const spacesGateway = createPort<SpacesGateway>("Spaces for agents");
