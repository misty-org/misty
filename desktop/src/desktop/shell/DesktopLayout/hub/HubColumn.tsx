import { useMemo, type ReactNode } from "react";
import { RowGroupStack } from "@misty/ui";
import { TitledSettingsSection } from "@/features/settings";
import { useFocusSettingRow } from "@/features/settings/use_focus_setting_row";
import type { HubSection as HubSectionId } from "@/shared/lib/hub_route";

/** A part of the Hub that is a column of sections. It opens at the one a link asked for. */
export function HubColumn({
  at,
  row,
  children,
}: {
  at?: HubSectionId;
  /** The label of the one setting it asked for. */
  row?: string;
  children: ReactNode;
}) {
  const focus = useMemo(() => ({ label: row || (at ? `page:${at}` : ""), request: 0 }), [at, row]);
  const content = useFocusSettingRow(focus);
  return (
    <div data-settings-scroller className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
      <RowGroupStack ref={content} className="w-full px-(--ui-page-inset) pt-4 pb-12">
        {children}
      </RowGroupStack>
    </div>
  );
}

/** A section a link can open the Hub at. Without a title, what it holds draws its own. */
export function HubSection({
  id,
  title,
  description,
  children,
}: {
  id: HubSectionId;
  title?: string;
  description?: ReactNode;
  children: ReactNode;
}) {
  const marks = { "data-settings-target": `page:${id}`, tabIndex: -1 };
  return title ? (
    <TitledSettingsSection title={title} section={id} description={description} {...marks}>
      {children}
    </TitledSettingsSection>
  ) : (
    <RowGroupStack {...marks} className="outline-none">
      {children}
    </RowGroupStack>
  );
}
