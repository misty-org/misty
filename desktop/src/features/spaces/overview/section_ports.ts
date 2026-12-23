import type { ComponentType } from "react";
import { createPort } from "@/shared/lib/seams";

export interface NativeEditorProps {
  spaceId: string;
  artifactId: string;
  workspaceTabId?: string;
}

export interface NativeEditorsBundle {
  Docs: ComponentType<NativeEditorProps>;
  Slides: ComponentType<NativeEditorProps>;
  Sheets: ComponentType<NativeEditorProps>;
  Canvas: ComponentType<NativeEditorProps>;
  Whiteboard: ComponentType<NativeEditorProps>;
  preload(section: string): Promise<void>;
}

export interface BlankOfficeFiles {
  createBlankDocxBytes(): Promise<Uint8Array>;
  createBlankXlsxBytes(): Promise<Uint8Array>;
  createBlankPptxBytes(): Promise<Uint8Array>;
}

export const nativeEditorsPort = createPort<NativeEditorsBundle>("nativeEditors");

export const blankOfficeFilesPort = createPort<BlankOfficeFiles>("blankOfficeFiles");
