export const openProjectsEvent = "misty:open-projects";

export function requestOpenProjects(): void {
  window.dispatchEvent(new CustomEvent(openProjectsEvent));
}
