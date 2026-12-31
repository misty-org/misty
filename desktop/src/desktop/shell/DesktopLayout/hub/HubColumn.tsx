import { useMemo, type ReactNode } from "react";
import { FramedBar, RowGroupStack, Separator, Text, cn } from "@misty-ui/desktop";
import { TitledSettingsSection } from "@/features/settings";
import { useFocusSettingRow } from "@/features/settings/useFocusSettingRow";
import type { DeviceSection } from "@/shared/lib/devicesDialog";
import type { HubSection as HubSectionId } from "@/shared/lib/hubRoute";

type SectionId = HubSectionId | DeviceSection | "server";

/** Single clean header row for a Hub section pane. */
export function HubHeader({
  title,
  start,
  children,
}: {
  title: string;
  start?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <>
      <FramedBar
        aria-label={title}
        start={
          <div className="flex min-w-0 items-center gap-2">
            <Text as="h1" size="title" weight="semibold" tone="bright" className="min-w-0">
              {title}
            </Text>
            {start}
          </div>
        }
      >
        {children}
      </FramedBar>
      <Separator />
    </>
  );
}

/** A part of the Hub that is a column of sections. It opens at the one a link asked for. */
export function HubColumn({
  at,
  row,
  inDialog,
  wide,
  children,
}: {
  at?: SectionId;
  /** The label of the one setting it asked for. */
  row?: string;
  /** When rendered inside a scrollable dialog body, omit the outer scroller and page margins. */
  inDialog?: boolean;
  /** Wider reading measure for dashboard-style pages such as Health. */
  wide?: boolean;
  children: ReactNode;
}) {
  const focus = useMemo(() => ({ label: row || (at ? `page:${at}` : ""), request: 0 }), [at, row]);
  const content = useFocusSettingRow(focus);
  if (inDialog) {
    return (
      <RowGroupStack ref={content} className="w-full pb-2">
        {children}
      </RowGroupStack>
    );
  }
  return (
    <div data-settings-scroller className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto">
      <RowGroupStack
        ref={content}
        className={cn(
          "mx-auto w-full px-(--ui-page-inset) pt-5 pb-12",
          wide ? "max-w-4xl" : "max-w-3xl",
        )}
      >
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
  id: SectionId;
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
