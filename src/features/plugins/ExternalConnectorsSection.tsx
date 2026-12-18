import { useMemo, useState } from "react";
import { Checkbox, SectionHeading, Surface, Text } from "@misty/ui";
import { ByoConnectorCard } from "./ByoConnectorCard";
import { LocalBridgesPanel } from "./LocalBridgesPanel";
import { OAuthBrokerConnect } from "./OAuthBrokerConnect";
import {
  GOOGLE_WORKSPACE_SCOPE_GROUPS,
  buildGoogleWorkspaceScope,
  type GoogleWorkspaceScopeGroupId,
} from "./oauth_broker_client";

const OPTIONAL_GOOGLE_GROUPS: GoogleWorkspaceScopeGroupId[] = [
  "gmail_readonly",
  "gmail_compose",
  "calendar",
  "drive_readonly",
];

const BYO_BOT_CARDS = [
  {
    provider: "telegram" as const,
    name: "Telegram",
    description: "Run private Telegram bot sessions backed by your local Misty host.",
    placeholder: "Paste BotFather token",
  },
  {
    provider: "whatsapp" as const,
    name: "WhatsApp",
    description: "Receive summaries and approvals from your Misty agents on WhatsApp Cloud API.",
    placeholder: "Paste WhatsApp Cloud API token",
  },
  {
    provider: "teams" as const,
    name: "Microsoft Teams",
    description: "Bring Misty agents into Microsoft Teams channels with Bot Framework credentials.",
    placeholder: "Paste Teams Bot Framework secret",
  },
] as const;

export function ExternalConnectorsSection() {
  const [selectedGoogleGroups, setSelectedGoogleGroups] = useState<GoogleWorkspaceScopeGroupId[]>([
    "profile",
  ]);

  const googleScope = useMemo(
    () => buildGoogleWorkspaceScope(selectedGoogleGroups),
    [selectedGoogleGroups],
  );

  const toggleGoogleGroup = (id: GoogleWorkspaceScopeGroupId, checked: boolean) => {
    setSelectedGoogleGroups((prev) => {
      if (checked) return prev.includes(id) ? prev : [...prev, id];
      return prev.filter((item) => item !== id);
    });
  };

  return (
    <section className="mx-auto flex w-full max-w-5xl flex-col gap-4 px-5 pb-8">
      <SectionHeading title="External bot connectors" />
      <Text size="meta" tone="muted" wrap>
        Connect OAuth messaging platforms, Google Workspace with least-privilege scopes, BYO bot
        tokens, or opt-in local bridges. All tokens are stored only in your OS keyring.
      </Text>

      <div className="flex flex-col gap-2.5">
        {(
          [
            { id: "slack", name: "Slack" },
            { id: "discord", name: "Discord" },
            { id: "lark", name: "Lark" },
          ] as const
        ).map((item) => (
          <Surface
            key={item.id}
            tone="card"
            edge="hairline"
            radius="lg"
            className="flex flex-col gap-2 p-4"
          >
            <Text size="body" weight="semibold" tone="bright">
              {item.name}
            </Text>
            <OAuthBrokerConnect provider={item.id} deferLoad />
          </Surface>
        ))}
        <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-3 p-4">
          <Text size="body" weight="semibold" tone="bright">
            Google Workspace
          </Text>
          <OAuthBrokerConnect provider="google" scope={googleScope} deferLoad />
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            {OPTIONAL_GOOGLE_GROUPS.map((groupId) => {
              const info = GOOGLE_WORKSPACE_SCOPE_GROUPS[groupId];
              const checked = selectedGoogleGroups.includes(groupId);
              return (
                <label key={groupId} className="flex items-start gap-2">
                  <Checkbox
                    aria-label={info.label}
                    checked={checked}
                    onCheckedChange={(val) => toggleGoogleGroup(groupId, val === true)}
                  />
                  <div className="flex min-w-0 flex-col">
                    <Text size="caption" weight="medium">
                      {info.label}
                    </Text>
                    <Text size="meta" tone="muted" wrap>
                      {info.description}
                    </Text>
                  </div>
                </label>
              );
            })}
          </div>
        </Surface>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {BYO_BOT_CARDS.map((card) => (
          <ByoConnectorCard
            key={card.provider}
            provider={card.provider}
            name={card.name}
            description={card.description}
            placeholder={card.placeholder}
          />
        ))}
      </div>

      <LocalBridgesPanel />
    </section>
  );
}
