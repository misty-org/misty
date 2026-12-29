import type { ReactNode } from "react";
import { ChoiceGroup, FramedBar } from "@misty/ui";
import type { HubPart } from "@/shared/lib/hub_route";
import { hubParts } from "./hub_parts";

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
