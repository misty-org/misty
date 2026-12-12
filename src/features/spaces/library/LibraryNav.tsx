import { NavList, NavRow, OverflowFadeText } from "@misty/ui";
import { libraryApps } from "./library_apps";

/** The Library's side list: each app's icon and name, the open one filled. */
export function LibraryNav({ current, onPick }: { current: string; onPick(id: string): void }) {
  return (
    <nav aria-label="Library apps" className="misty-scrollbar size-full overflow-y-auto p-2">
      <NavList>
        {libraryApps.map((app) => {
          const Icon = app.icon;
          return (
            <NavRow
              key={app.id}
              tone="page"
              compact
              current={current === app.id}
              onClick={() => onPick(app.id)}
            >
              <Icon aria-hidden />
              <OverflowFadeText>{app.name}</OverflowFadeText>
            </NavRow>
          );
        })}
      </NavList>
    </nav>
  );
}
