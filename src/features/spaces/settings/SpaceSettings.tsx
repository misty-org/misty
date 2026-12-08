import { useState } from "react";
import { ShieldCheck, SlidersHorizontal, Users, X } from "lucide-react";
import {
  BackButton,
  FramedBar,
  IconButton,
  RowGroupStack,
  Text,
  WorkspaceOverlay,
} from "@misty/ui";
import type { Space } from "@/features/spaces/api/dto/entities";
import { useSettingsDraftsHost } from "@/features/spaces/components/SettingsDrafts";
import { spaceNavigationName } from "@/features/spaces/routes/space_lifecycle";
import { DesktopSettingsFrame } from "@/features/settings/components/DesktopSettingsUI";
import { SpaceDangerSection, SpaceGeneralSection } from "./OverviewPage";
import { SpacePeopleSections } from "./PeoplePage";
import { SpaceRolesSection, SpaceRolesView } from "./RolesPage";
import { useRolesView } from "./roles_view_store";
import { spaceSettingsPages, type SpaceSettingsPage } from "./space_settings_pages";

const pageEntries = {
  overview: { id: "overview", label: "General", icon: SlidersHorizontal },
  people: { id: "people", label: "People", icon: Users },
  roles: { id: "roles", label: "Access", icon: ShieldCheck },
} as const;

export function SpaceSettings(props: {
  space: Space;
  page: SpaceSettingsPage | null;
  onClose: () => void;
}) {
  const { space, page, onClose } = props;
  const pages = spaceSettingsPages(space);
  const open = Boolean(page && pages.length);
  const [shown, setShown] = useState<SpaceSettingsPage | null>(page);
  const [asked, setAsked] = useState(page);
  if (page !== asked) {
    setAsked(page);
    if (page) setShown(page);
  }
  const active = shown && pages.includes(shown) ? shown : (pages[0] ?? "people");
  const pick = useRolesView((state) => state.bySpace[space.id]);
  const view = useRolesView.getState();
  const roles = pages.includes("roles") ? pick : undefined;
  const close = () => {
    if (pick) view.close(space.id);
    onClose();
  };
  const drafts = useSettingsDraftsHost(close);
  const name = `${spaceNavigationName(space)} preferences`;

  return (
    <WorkspaceOverlay open={open} onClose={drafts.close} ariaLabel={name} size="compact">
      {roles ? (
        <div className="flex h-full min-h-0 flex-col">
          <FramedBar
            start={
              <div className="flex min-w-0 items-center gap-1">
                <BackButton label="Back to access" onClick={() => view.close(space.id)} />
                <Text as="h1" size="title" weight="semibold" tone="bright">
                  Access
                </Text>
              </div>
            }
          >
            <IconButton label={`Close ${name.toLowerCase()}`} onClick={drafts.close}>
              <X />
            </IconButton>
          </FramedBar>
          <div className="min-h-0 flex-1">
            <SpaceRolesView
              space={space}
              pick={roles}
              onPick={(next) => view.show(space.id, next)}
            />
          </div>
        </div>
      ) : (
        drafts.provide(
          <DesktopSettingsFrame
            presentation="overlay"
            ariaLabel={name}
            title={pageEntries[active].label}
            activeId={active}
            navigationLabel="Preferences sections"
            items={pages.map((id) => pageEntries[id])}
            onSelect={setShown}
            onClose={drafts.close}
            saveBar={drafts.bar}
          >
            <RowGroupStack>
              {active === "overview" ? (
                <>
                  <SpaceGeneralSection space={space} />
                  <SpaceDangerSection space={space} />
                </>
              ) : active === "people" ? (
                <SpacePeopleSections space={space} />
              ) : (
                <SpaceRolesSection space={space} onOpen={(next) => view.show(space.id, next)} />
              )}
            </RowGroupStack>
          </DesktopSettingsFrame>,
        )
      )}
    </WorkspaceOverlay>
  );
}
