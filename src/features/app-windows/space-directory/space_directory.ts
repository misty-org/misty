import { createPort } from "@/shared/lib/seams";
import { spaceWindow } from "@/features/app-windows/tabs/space_window";

export interface SpaceSummary {
  id: string;
  name: string;
  role?: string;
}

export function windowSpace<T extends SpaceSummary>(spaces: T[]): T | undefined {
  const own = spaceWindow();
  return own.spaceId ? spaces.find((space) => space.id === own.spaceId) : undefined;
}

interface SpacesView {
  spaces: SpaceSummary[];
  load: (options?: { force?: boolean; accountId?: string }) => Promise<void>;
}

interface SpacesDirectory {
  <T>(selector: (state: SpacesView) => T): T;
  getState(): SpacesView;
}

export const spacesDirectory = createPort<SpacesDirectory>("the list of Spaces");

export function useSpacesDirectory<T>(selector: (state: SpacesView) => T): T {
  return spacesDirectory.get()(selector);
}

export function spacesSnapshot(): SpacesView {
  return spacesDirectory.get().getState();
}
