import type { ComponentType } from "react";
import { ChannelsSection } from "@/features/engine-config/channels/ChannelsSection";
import { ClisSection } from "@/features/engine-config/clis";
import type { SettingsContentProps, SettingsSection } from "@/features/settings";

export const agentsSettingsSections = {
  "engines-clis": () => <ClisSection />,
  "engines-channels": () => <ChannelsSection />,
} satisfies Partial<Record<SettingsSection, ComponentType<SettingsContentProps>>>;
