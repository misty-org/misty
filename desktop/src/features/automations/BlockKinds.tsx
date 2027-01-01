import { useMemo, type ReactElement } from "react";
import { coreBlocks, type BlockGroup } from "@misty/agent-kit/workflows";
import { BlockIcon, ServiceIcon } from "./BlockIcon";
import { useList } from "./workflowLists";

export interface KindRow {
  type: string;
  name: string;
  description: string;
  group: BlockGroup;
  icon: ReactElement;
}

export const kindTitles: Record<BlockGroup, string> = {
  triggers: "Triggers",
  blocks: "Blocks",
  services: "Integrations",
};
export const kindGroups = ["triggers", "blocks", "services"] as const;

/** Every block there is: Misty's own, then one for each service. */
export function useBlockKinds() {
  const { items: services, problem, reload } = useList("services");
  const kinds = useMemo<KindRow[]>(
    () => [
      ...coreBlocks.map(({ type, name, description, group }) => ({
        type,
        name,
        description,
        group,
        icon: <BlockIcon type={type} />,
      })),
      ...(services ?? []).map((service) => ({
        type: service.type,
        name: service.name,
        description: service.description,
        group: "services" as const,
        icon: <ServiceIcon service={service} />,
      })),
    ],
    [services],
  );
  return { kinds, problem, reload };
}
