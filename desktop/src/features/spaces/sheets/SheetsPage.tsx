import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";
import { SheetsEditorView } from "./SheetsEditorView";

export function SheetsPage({ artifact }: { artifact: Artifact }) {
  return <SheetsEditorView key={artifact.id} artifact={artifact} />;
}
