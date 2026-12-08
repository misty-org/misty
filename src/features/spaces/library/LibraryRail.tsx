import { CustomizableBar, RailButton, type BarItem } from "@misty/ui";
import { useRailLayout } from "@/shared/lib/use_rail_layout";
import { libraryApps } from "./library_apps";

const appIds = libraryApps.map((app) => app.id);

/** The Library's icon rail: each app's icon with its name under it, in the order the person chose. */
export function LibraryRail({ current, onPick }: { current: string; onPick(id: string): void }) {
  const { layout, save, reset } = useRailLayout("library", appIds);
  const items: Record<string, BarItem> = Object.fromEntries(
    libraryApps.map((app) => {
      const Icon = app.icon;
      return [
        app.id,
        {
          label: app.name,
          node: (
            <RailButton
              label={app.name}
              current={current === app.id}
              onClick={() => onPick(app.id)}
            >
              <Icon />
            </RailButton>
          ),
        },
      ];
    }),
  );
  return (
    <nav aria-label="Library apps" className="size-full px-2 py-2">
      <CustomizableBar
        label="Library apps"
        axis="y"
        items={items}
        layout={layout}
        onChange={save}
        onReset={reset}
        className="w-full items-stretch gap-1"
      />
    </nav>
  );
}
