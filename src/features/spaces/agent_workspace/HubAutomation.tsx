import { Text } from "@misty/ui";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import type { AutomationProps } from "./use_automation";
import { EventTriggersPanel } from "./EventTriggersPanel";
import { HubAutomationPanel } from "./HubAutomationPanel";

export function HubAutomation(props: AutomationProps) {
  const { user, transitioning } = useAuth();
  const allowed = useSpacesStore(
    (state) => !state.referenceOnly && state.spaces.some((space) => space.id === props.spaceId),
  );
  if (!user?.id || transitioning || !allowed)
    return <Text wrap>Sign in and connect to this Space to manage automation.</Text>;
  if (props.mode === "events")
    return (
      <EventTriggersPanel
        key={JSON.stringify([user.id, props.spaceId, props.workspace?.id])}
        accountId={user.id}
        {...props}
      />
    );
  return (
    <HubAutomationPanel
      key={JSON.stringify([user.id, props.spaceId, props.mode, props.workspace?.id])}
      accountId={user.id}
      {...props}
    />
  );
}
