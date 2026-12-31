import type { ReactNode } from "react";
import { ChoiceGroup, FramedBar } from "@misty-ui/desktop";
import type { HubPart } from "@/shared/lib/hubRoute";
import { hubParts } from "./hubParts";

export function HubBar({
  part,
  onPart,
  children,
}: {
  part: HubPart;
  onPart(part: HubPart): void;
  /** What the open part adds, such as whose extensions it shows. */
  children?: ReactNode;
}) {
  return (
    <FramedBar
      aria-label="Hub"
      start={
        <ChoiceGroup<HubPart>
          label="Hub parts"
          track="bare"
          value={part}
          onChange={onPart}
          options={hubParts}
        />
      }
    >
      {children}
    </FramedBar>
  );
}
