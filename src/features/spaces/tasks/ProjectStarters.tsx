import { EmptyState } from "@misty/ui";

export function ProjectStarters(props: {
  spaceId: string;
  title: string;
  onNewProject?: (guided: boolean) => void;
}) {
  const make = props.onNewProject;
  return make ? (
    <EmptyState title={props.title} action={{ label: "New project", onClick: () => make(false) }} />
  ) : (
    <EmptyState title={props.title} />
  );
}
