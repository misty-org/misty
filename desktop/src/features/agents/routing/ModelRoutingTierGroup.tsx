import { useId } from "react";
import {
  ArrowDown,
  ArrowUp,
  GripVertical,
  MoreHorizontal,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import {
  AgentLogo,
  Badge,
  Button,
  IconButton,
  ListRow,
  MenuItem,
  RowTools,
  reorderIds,
  usePointerReorder,
} from "@misty-ui/desktop";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { DesktopSettingsRow as Row, DesktopSettingsSection as Section } from "@features/settings";
import { matchingModelsForEntry } from "./modelRoutingEngine";
import { moveRoutingTier, reorderTierEntries, type RoutingTier } from "./modelRoutingStore";

/** One tier as a labelled group of its models, among the other groups of the page. */
export function ModelRoutingTierGroup({
  tier,
  tierIndex,
  totalTiers,
  installedEngineIds,
  modelsByEngine,
  onAddModel,
  onRename,
  onDeleteTier,
  onRemoveEntry,
}: {
  tier: RoutingTier;
  tierIndex: number;
  totalTiers: number;
  installedEngineIds: ReadonlySet<string>;
  modelsByEngine: Record<string, EngineModel[]>;
  onAddModel: (tierId: string) => void;
  onRename: (tier: RoutingTier) => void;
  onDeleteTier: (tier: RoutingTier) => void;
  onRemoveEntry: (tierId: string, entryId: string, label: string) => void;
}) {
  const scope = useId();
  const entryIds = tier.entries.map((entry) => entry.id);
  const move = (id: string, target: string, after: boolean) =>
    reorderTierEntries(tier.id, reorderIds(entryIds, [id], target, after));
  const reorder = usePointerReorder<HTMLDivElement>({
    scope,
    axis: "y",
    getDrag: (id) => {
      const entry = tier.entries.find((item) => item.id === id);
      return entry ? { id, label: entry.label || entry.model } : null;
    },
    onDrop: (drag, target, after) => move(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = entryIds[entryIds.indexOf(id) + direction];
      if (target) move(id, target, direction === 1);
    },
  });
  return (
    <Section
      title={tier.name}
      section={`tier-${tier.id}`}
      action={{
        label: `${tier.name} actions`,
        icon: MoreHorizontal,
        menu: (
          <>
            <MenuItem icon={Plus} label="Add model" onSelect={() => onAddModel(tier.id)} />
            <MenuItem icon={Pencil} label="Rename" onSelect={() => onRename(tier)} />
            <MenuItem
              icon={ArrowUp}
              label="Move up"
              disabled={tierIndex === 0}
              onSelect={() => moveRoutingTier(tier.id, "up")}
            />
            <MenuItem
              icon={ArrowDown}
              label="Move down"
              disabled={tierIndex === totalTiers - 1}
              onSelect={() => moveRoutingTier(tier.id, "down")}
            />
            <MenuItem icon={Trash2} label="Remove" danger onSelect={() => onDeleteTier(tier)} />
          </>
        ),
      }}
    >
      {tier.entries.length === 0 ? (
        <Row label="No models yet" description="Add a model or a pattern such as *opus*.">
          <Button onClick={() => onAddModel(tier.id)}>Add model</Button>
        </Row>
      ) : (
        <div {...reorder} className="flex flex-col">
          {tier.entries.map((entry) => {
            const installed = installedEngineIds.has(entry.engine);
            const matches = matchingModelsForEntry(entry, modelsByEngine);
            const noPatternMatch =
              installed &&
              entry.kind === "pattern" &&
              (modelsByEngine[entry.engine]?.length ?? 0) > 0 &&
              matches.length === 0;
            const label = entry.label || entry.model;
            const details = [
              engineName(entry.engine),
              entry.kind === "pattern" ? `pattern ${entry.model}` : entry.model,
              entry.effort ? `${entry.effort} effort` : null,
            ]
              .filter(Boolean)
              .join(", ");
            return (
              <div key={entry.id} data-reorder-item={entry.id}>
                <ListRow
                  data-reorder-handle=""
                  data-reorder-preview=""
                  className="cursor-grab active:cursor-grabbing"
                  leading={
                    <span className="flex items-center gap-2">
                      <GripVertical className="size-(--ui-icon)" />
                      <AgentLogo agent={entry.engine} />
                    </span>
                  }
                  label={label}
                  description={details}
                  badge={
                    !installed ? (
                      <Badge tone="amber">Not installed</Badge>
                    ) : noPatternMatch ? (
                      <Badge tone="amber">No match</Badge>
                    ) : undefined
                  }
                  trailing={
                    <RowTools>
                      <IconButton
                        label={`Remove ${label}`}
                        variant="quiet"
                        data-reorder-ignore=""
                        onClick={() => onRemoveEntry(tier.id, entry.id, label)}
                      >
                        <Trash2 />
                      </IconButton>
                    </RowTools>
                  }
                />
              </div>
            );
          })}
        </div>
      )}
    </Section>
  );
}
