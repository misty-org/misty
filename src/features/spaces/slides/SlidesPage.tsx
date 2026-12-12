import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { SlidesEditorView } from "./SlidesEditorView";

export function SlidesPage({ artifact }: { artifact: Artifact }) {
  return <SlidesEditorView key={artifact.id} artifact={artifact} />;
}
