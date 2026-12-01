import { ProjectCloneDialog } from "./ProjectCloneDialog";
import { useProjectPlaceRequest } from "./project_place";

export function ProjectPlaceHost() {
  const request = useProjectPlaceRequest((state) => state.request);
  if (!request) return null;
  return (
    <ProjectCloneDialog
      key={request.project.id}
      project={request.project}
      onClose={() => request.answer(null)}
      onCloned={(project) => request.answer(project)}
    />
  );
}
