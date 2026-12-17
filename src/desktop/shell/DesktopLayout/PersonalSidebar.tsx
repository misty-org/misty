import { useAuth } from "@/features/account";
import type { WorkspaceView } from "@/features/app-windows";
import { SpaceSidebarLayout } from "./SpaceSidebarLayout";
import { useFocusedRoute } from "./SpaceNavigator";
import { PersonalPlaces, PersonalMessages } from "./PersonalNavigation";

export function PersonalSidebar({ onOpen }: { onOpen(view: WorkspaceView): void }) {
  const route = useFocusedRoute();
  const { user } = useAuth();
  return (
    <SpaceSidebarLayout
      heading={null}
      conversationLabel="Personal conversations"
      places={<PersonalPlaces route={route} onOpen={onOpen} />}
    >
      <PersonalMessages key={user?.id} route={route} onOpen={onOpen} />
    </SpaceSidebarLayout>
  );
}
