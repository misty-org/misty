import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { SlidesEditorView } from "./SlidesEditorView";

export function SlidesPage({ artifact }: { artifact: Artifact }) {
  return <SlidesEditorView key={artifact.id} artifact={artifact} />;
}
