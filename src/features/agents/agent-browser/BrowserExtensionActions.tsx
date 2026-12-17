import { Puzzle } from "lucide-react";
import { IconButton, Popover, PopoverContent, PopoverTrigger, Text } from "@misty/ui";
import {
  useBrowserActionRenderer,
  useBrowserExtensionActions,
} from "@/shared/lib/plugin_browser_actions";

export function BrowserExtensionActions({ isPrivate }: { isPrivate: boolean }) {
  const actions = useBrowserExtensionActions();
  const renderPopup = useBrowserActionRenderer();

  if (isPrivate || actions.length === 0) return null;

  return (
    <div className="flex items-center gap-1" aria-label="Browser extensions">
      {actions.map((action) => (
        <Popover key={action.actionKey}>
          <PopoverTrigger asChild>
            <IconButton label={action.title}>
              <Puzzle aria-hidden />
            </IconButton>
          </PopoverTrigger>
          <PopoverContent align="end" size="md">
            <div className="p-3">
              <div className="mb-2 flex items-center justify-between border-b pb-2">
                <Text size="body" weight="semibold" tone="bright">
                  {action.title}
                </Text>
                <Text size="meta" tone="muted">
                  {action.pluginName}
                </Text>
              </div>
              {renderPopup ? (
                <div className="min-h-40">{renderPopup(action)}</div>
              ) : (
                <Text size="meta" tone="muted">
                  Extension popup unavailable.
                </Text>
              )}
            </div>
          </PopoverContent>
        </Popover>
      ))}
    </div>
  );
}
