import type { ReactNode } from "react";
import { PaneLoading, RowGroupStack } from "@misty-ui/desktop";
import type {
  ChannelOverwrite,
  Space,
  SpaceConversation,
  SpaceRoleDef,
} from "@/features/spaces/api/dto/entities";
import { SpaceDangerSection, SpaceGeneralSection } from "./OverviewPage";
import { SpaceSecuritySection } from "./SpaceSecuritySection";
import { SpaceInvitationsPage, SpacePeoplePage } from "./PeoplePage";
import { SpaceRolePage, type useSpaceRolesState } from "./RolesPage";
import { SpaceChannelPage } from "./SpaceChannelPage";
import { SpaceAuditLogPage, SpaceBansPage, SpaceReportsPage } from "./SpaceModerationPages";
import { SpaceAutoModPage } from "./SpaceAutoModPage";
import { SpaceDMPrivacyPage } from "./SpaceDMPrivacyPage";
import { SpaceExpressionPage } from "./SpaceExpressionPage";
import { SpaceInsightsPage } from "./SpaceInsightsPage";
import { SpaceOnboardingPage } from "./SpaceOnboardingPages";
import { TeamEnvironmentSection } from "./team-env/TeamEnvironmentSection";

export type SpaceSettingsContentRoute =
  | { kind: "general" }
  | { kind: "people" }
  | { kind: "invitations" }
  | { kind: "onboarding" }
  | { kind: "expression" }
  | { kind: "insights" }
  | { kind: "team-env" }
  | { kind: "privacy" }
  | { kind: "reports" }
  | { kind: "bans" }
  | { kind: "automod" }
  | { kind: "audit-log" }
  | { kind: "role"; id: string; initialTab?: "customize" | "permissions" | "members" }
  | { kind: "channel"; id: string };

export function SpaceSettingsContent(props: {
  space: Space;
  route: SpaceSettingsContentRoute;
  channels: SpaceConversation[];
  rolesState: ReturnType<typeof useSpaceRolesState>;
  activeRole?: SpaceRoleDef;
  activeChannel?: SpaceConversation;
  canChannels: boolean;
  saveChannelAccess(channel: SpaceConversation, overwrites: ChannelOverwrite[]): Promise<void>;
  setRoute(next: SpaceSettingsContentRoute): void;
  close(): void;
  renderBar(controls: { start?: ReactNode; actions?: ReactNode }): ReactNode;
}) {
  const { space, route, channels, rolesState, activeRole, activeChannel, renderBar } = props;
  if (route.kind === "general") {
    return (
      <RowGroupStack>
        <SpaceGeneralSection space={space} />
        <SpaceSecuritySection space={space} />
        <SpaceDangerSection space={space} />
      </RowGroupStack>
    );
  }
  if (route.kind === "people") return <SpacePeoplePage space={space} bar={renderBar} />;
  if (route.kind === "invitations") return <SpaceInvitationsPage space={space} bar={renderBar} />;
  if (route.kind === "onboarding") {
    return <SpaceOnboardingPage space={space} channels={channels} bar={renderBar} />;
  }
  if (route.kind === "expression") return <SpaceExpressionPage space={space} bar={renderBar} />;
  if (route.kind === "insights") return <SpaceInsightsPage space={space} bar={renderBar} />;
  if (route.kind === "team-env") return <TeamEnvironmentSection space={space} />;
  if (route.kind === "privacy") return <SpaceDMPrivacyPage space={space} bar={renderBar} />;
  if (route.kind === "reports") return <SpaceReportsPage space={space} bar={renderBar} />;
  if (route.kind === "bans") return <SpaceBansPage space={space} bar={renderBar} />;
  if (route.kind === "automod") {
    return <SpaceAutoModPage space={space} channels={channels} bar={renderBar} />;
  }
  if (route.kind === "audit-log") {
    return <SpaceAuditLogPage space={space} members={rolesState.members ?? []} bar={renderBar} />;
  }
  if (route.kind === "role") {
    return activeRole ? (
      <SpaceRolePage
        key={activeRole.id}
        role={activeRole}
        state={rolesState}
        initialTab={route.initialTab}
        onGone={() => props.setRoute({ kind: "role", id: rolesState.everyone?.id ?? "" })}
        onDuplicated={(id) => props.setRoute({ kind: "role", id, initialTab: "customize" })}
        onPreviewRole={props.close}
        bar={renderBar}
      />
    ) : (
      <PaneLoading label="Loading roles" />
    );
  }
  return activeChannel ? (
    <SpaceChannelPage
      key={activeChannel.id}
      channel={activeChannel}
      state={rolesState}
      editable={props.canChannels}
      onSave={props.saveChannelAccess}
      bar={renderBar}
    />
  ) : (
    <PaneLoading label="Loading channels" />
  );
}
