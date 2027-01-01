import { useCallback, useEffect, useState } from "react";
import { PanelsTopLeft, RefreshCw } from "lucide-react";
import {
  ActionBar,
  Badge,
  ChoiceGroup,
  ErrorState,
  MenuCheckItem,
  PaneLoading,
  RowGroupStack,
  Text,
} from "@misty-ui/desktop";
import type { Space } from "@features/spaces/api/dto/entities";
import { spaceNavigationName } from "@misty/live/spaces/spaceLifecycle";
import { TeamApprovalRulesPanel } from "./TeamApprovalRulesPanel";
import { TeamExtensionsPanel } from "./TeamExtensionsPanel";
import { TeamModelGuidePanel } from "./TeamModelGuidePanel";
import { useTeamEnvStore } from "@features/spaces/team-environment";

type TeamEnvTab = "policy" | "extensions" | "guide";

export function TeamEnvironmentSection({
  space,
  initialTab = "policy",
}: {
  space: Space;
  initialTab?: TeamEnvTab;
}) {
  const [tab, setTab] = useState<TeamEnvTab>(initialTab);
  const entry = useTeamEnvStore((state) => state.bySpace[space.id]);
  const spaceName = spaceNavigationName(space);

  const reload = useCallback(async () => {
    useTeamEnvStore.getState().setActiveSpaceId(space.id);
    await useTeamEnvStore.getState().loadEnvironment(space.id, { force: true });
  }, [space.id]);

  useEffect(() => {
    useTeamEnvStore.getState().setActiveSpaceId(space.id);
    void useTeamEnvStore.getState().loadEnvironment(space.id);
  }, [space.id]);

  const env = entry?.environment ?? null;
  const loading = entry?.loading ?? true;
  const error = entry?.error ?? "";

  if (!env && error) {
    return (
      <ErrorState
        inline
        title="Team environment couldn't load"
        line={error}
        action={{ label: "Try again", icon: RefreshCw, onClick: () => void reload() }}
      />
    );
  }

  if (!env && loading) {
    return <PaneLoading label="Team environment" inline />;
  }

  if (!env) return null;

  const sections: { value: TeamEnvTab; label: string }[] = [
    { value: "policy", label: "Approval rules" },
    {
      value: "extensions",
      label: `Skills & MCP (${env.skills.length + env.mcp_servers.length})`,
    },
    { value: "guide", label: "Model guide" },
  ];

  return (
    <RowGroupStack>
      <ActionBar
        label="Team environment"
        items={[
          {
            id: "section",
            icon: PanelsTopLeft,
            label: sections.find((section) => section.value === tab)!.label,
            priority: 2,
            render: () => (
              <ChoiceGroup
                label="Team environment section"
                value={tab}
                options={sections}
                onChange={setTab}
              />
            ),
            menu: sections.map((section) => (
              <MenuCheckItem
                key={section.value}
                label={section.label}
                checked={section.value === tab}
                closeOnSelect
                onCheckedChange={() => setTab(section.value)}
              />
            )),
          },
          {
            id: "refresh",
            icon: RefreshCw,
            label: "Refresh",
            priority: 1,
            place: "end",
            disabled: loading,
            onSelect: () => void reload(),
          },
        ]}
        end={<Badge variant="secondary">{env.can_edit ? "Space admin" : "Read only"}</Badge>}
      />

      {error ? (
        <Text size="meta" tone="danger" wrap>
          {error}
        </Text>
      ) : null}

      {tab === "policy" ? (
        <TeamApprovalRulesPanel
          spaceId={space.id}
          spaceName={spaceName}
          policy={env.approval_policy}
          onReload={reload}
        />
      ) : tab === "extensions" ? (
        <TeamExtensionsPanel
          spaceId={space.id}
          spaceName={spaceName}
          canEdit={env.can_edit}
          skills={env.skills}
          mcpServers={env.mcp_servers}
        />
      ) : (
        <TeamModelGuidePanel
          spaceId={space.id}
          spaceName={spaceName}
          guide={env.model_guide}
          onReload={reload}
        />
      )}
    </RowGroupStack>
  );
}
