import { useNavigate } from "react-router-dom";
import { SettingsBlocks, useSettingsControls } from "@/features/settings/SettingsBlocks";
import type { HubSettingsArea } from "@/features/settings/SettingsRegistry";
import type { HubSection as HubSectionId } from "@/shared/lib/hub_route";
import { HubColumn } from "./HubColumn";

/** How this computer is set up for one thing. Each change saves itself. */
export function HubSettingsBlocks({ area }: { area: HubSettingsArea }) {
  const navigate = useNavigate();
  const controls = useSettingsControls((path) => void navigate(path));
  return <SettingsBlocks area={area} controls={controls} />;
}

/** A part of the Hub that is only such settings. */
export function HubSettings({
  area,
  at,
  row,
  wide,
}: {
  area: HubSettingsArea;
  at?: HubSectionId;
  row?: string;
  wide?: boolean;
}) {
  return (
    <HubColumn at={at} row={row} wide={wide}>
      <HubSettingsBlocks area={area} />
    </HubColumn>
  );
}
