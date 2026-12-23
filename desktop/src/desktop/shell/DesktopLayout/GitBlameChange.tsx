import type { ComponentProps } from "react";
import { DiffView } from "@misty/ui";

/** The line's own change. It loads when the blame popover opens, so the diff view stays out of startup. */
export function GitBlameChange({ change }: { change: ComponentProps<typeof DiffView>["input"] }) {
  return <DiffView input={change} layout="unified" />;
}
