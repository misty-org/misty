import type { ComponentType } from "react";
import { ChannelsSection } from "@/features/engine-config/channels";
import { ClisSection } from "@/features/engine-config/clis";
import { EnvironmentSection } from "@/features/engine-config/environment";
import { UsageLimitsSection, UsageLogsSection, UsageSection } from "@/features/engine-config/usage";
import type { SettingsContentProps, SettingsSection } from "@/features/settings";

export const agentsSettingsSections = {
  "engines-clis": () => <ClisSection />,
  "engines-channels": () => <ChannelsSection />,
  "engines-environment": () => <EnvironmentSection />,
  "engines-usage": () => <UsageSection />,
  "engines-limits": () => <UsageLimitsSection />,
  "engines-logs": () => <UsageLogsSection />,
} satisfies Partial<Record<SettingsSection, ComponentType<SettingsContentProps>>>;
