import { create } from "zustand";
import { useChatProjects, type ChatProject } from "./chat_projects";

interface PlaceRequest {
  project: ChatProject;
  answer(project: ChatProject | null): void;
}

export const useProjectPlaceRequest = create<{ request: PlaceRequest | null }>(() => ({
  request: null,
}));

export async function projectWithPlace(
  spaceId: string,
  projectId: string,
): Promise<ChatProject | null> {
  const projects = await useChatProjects.getState().load(spaceId);
  const project = projects.find((each) => each.id === projectId);
  if (!project) throw new Error("That Project isn't in this Space anymore.");
  if (project.clone) return project;
  const earlier = useProjectPlaceRequest.getState().request;
  earlier?.answer(null);
  return new Promise((resolve) =>
    useProjectPlaceRequest.setState({
      request: {
        project,
        answer: (placed) => {
          useProjectPlaceRequest.setState({ request: null });
          resolve(placed);
        },
      },
    }),
  );
}
