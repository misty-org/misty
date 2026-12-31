import { useEffect, useState } from "react";
import { MenuItem, MenuSeparator, PaneLoading } from "@misty-ui/desktop";
import { disk, type AppChoice } from "@/features/file-access";

export function DiskOpenWithItems({ path, onOpen }: { path: string; onOpen(app: string): void }) {
  const [apps, setApps] = useState<AppChoice[] | null>(null);
  useEffect(() => {
    let live = true;
    void disk.appsFor(path).then(
      (found) => live && setApps(found),
      () => live && setApps([]),
    );
    return () => {
      live = false;
    };
  }, [path]);
  if (apps === null) return <PaneLoading label="Finding apps" row />;
  if (!apps.length) return <MenuItem label="No apps open this" disabled />;
  const ordered = [...apps.filter((app) => app.isDefault), ...apps.filter((app) => !app.isDefault)];
  return (
    <>
      {ordered.map((app, index) => (
        <div key={app.path} className="contents">
          <MenuItem
            label={app.isDefault ? `${app.name} (default)` : app.name}
            onSelect={() => onOpen(app.path)}
          />
          {index === 0 && app.isDefault && ordered.length > 1 ? <MenuSeparator /> : null}
        </div>
      ))}
    </>
  );
}
