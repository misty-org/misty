import { useEffect, useId, useMemo, useState } from "react";
import { GripVertical, Plus } from "lucide-react";
import {
  AgentLogo,
  Badge,
  Button,
  ChoiceGroup,
  EmptyState,
  ListRow,
  OptionSelect,
  PaneLoading,
  SearchField,
  Switch,
  notify,
  reorderIds,
  useConfirmDelete,
  usePointerReorder,
} from "@misty-ui/desktop";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { OFFERED_ENGINES, engineName } from "@misty/agent-kit/engines/engineNames";
import { listEngineModels, useEnginesList } from "@features/agents/engines/enginesApi";
import { DesktopSettingsRow as Row, DesktopSettingsSection as Section } from "@features/settings";
import { accountProfilesAPI, type AccountProfileView } from "@api/native/accountProfiles";
import { AUTO_WAIT_CAP_OPTIONS, formatWaitCapLabel } from "./limitWaitStore";
import {
  ROUTING_STEP_META,
  deleteRoutingTier,
  removeTierEntry,
  reorderRoutingSteps,
  resetModelRoutingConfig,
  restoreRoutingTier,
  restoreTierEntry,
  setFallbackTierId,
  setMaxWaitMs,
  setModelRoutingEnabled,
  setSwitchBackPolicy,
  toggleRoutingStep,
  useModelRoutingConfig,
  type RoutingStepId,
  type RoutingTier,
  type SwitchBackPolicy,
} from "./modelRoutingStore";
import { AddTierEntryDialog, TierNameDialog, type TierDialogState } from "./ModelRoutingDialogs";
import { ModelRoutingTester } from "./ModelRoutingTester";
import { ModelRoutingTierGroup } from "./ModelRoutingTierGroup";

const NO_FALLBACK_TIER = "__none__";

const SWITCH_BACK_OPTIONS: readonly { value: SwitchBackPolicy; label: string }[] = [
  { value: "ask", label: "Ask me" },
  { value: "auto", label: "Switch back" },
  { value: "stay", label: "Stay here" },
];

export function ModelRoutingSection() {
  const { config, loaded } = useModelRoutingConfig();
  const enginesResource = useEnginesList();
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const [tierQuery, setTierQuery] = useState("");
  const [modelsByEngine, setModelsByEngine] = useState<Record<string, EngineModel[]>>({});
  const [profilesByEngine, setProfilesByEngine] = useState<Record<string, AccountProfileView[]>>(
    {},
  );
  const [tierDialog, setTierDialog] = useState<TierDialogState>(null);
  const [entryDialogTierId, setEntryDialogTierId] = useState<string | null>(null);

  const engines = useMemo(() => enginesResource.data ?? [], [enginesResource.data]);
  const installedEngineIds = useMemo(
    () => new Set(engines.filter((item) => item.installed).map((item) => item.id)),
    [engines],
  );

  const defaultEntryEngine = useMemo(
    () => engines.find((item) => item.installed)?.id ?? OFFERED_ENGINES[0] ?? "claude",
    [engines],
  );

  const engineSelectOptions = useMemo(() => {
    const known = new Map<string, string>();
    for (const item of engines) {
      known.set(item.id, item.name || engineName(item.id));
    }
    for (const id of OFFERED_ENGINES) {
      if (!known.has(id)) known.set(id, engineName(id));
    }
    return [...known.entries()].map(([value, label]) => ({
      value,
      icon: <AgentLogo agent={value} />,
      label: installedEngineIds.has(value) ? label : `${label} (not installed)`,
    }));
  }, [engines, installedEngineIds]);

  useEffect(() => {
    let active = true;
    const targetEngines = [
      ...new Set([
        ...OFFERED_ENGINES,
        ...engines.filter((item) => item.installed).map((item) => item.id),
      ]),
    ];
    void Promise.all([
      Promise.all(
        targetEngines.map(async (id) => {
          const list = await listEngineModels(id).catch(() => [] as EngineModel[]);
          return [id, list] as const;
        }),
      ),
      accountProfilesAPI.list().catch(() => [] as AccountProfileView[]),
    ]).then(([modelEntries, allProfiles]) => {
      if (!active) return;
      setModelsByEngine(Object.fromEntries(modelEntries));
      const grouped: Record<string, AccountProfileView[]> = {};
      for (const profile of allProfiles) {
        if (!profile.enabled) continue;
        (grouped[profile.engine] ??= []).push(profile);
      }
      setProfilesByEngine(grouped);
    });
    return () => {
      active = false;
    };
  }, [engines]);

  const visibleTiers = useMemo(() => {
    const q = tierQuery.trim().toLowerCase();
    if (!q) return config.tiers;
    return config.tiers.filter(
      (tier) =>
        tier.name.toLowerCase().includes(q) ||
        tier.entries.some(
          (entry) =>
            entry.model.toLowerCase().includes(q) ||
            entry.engine.toLowerCase().includes(q) ||
            (entry.label?.toLowerCase().includes(q) ?? false),
        ),
    );
  }, [config.tiers, tierQuery]);

  const fallbackTierOptions = useMemo(
    () => [
      ...config.tiers.map((tier) => ({ value: tier.id, label: tier.name })),
      { value: NO_FALLBACK_TIER, label: "No tier, skip this step" },
    ],
    [config.tiers],
  );

  const waitCapOptions = useMemo(
    () =>
      AUTO_WAIT_CAP_OPTIONS.map((option) => ({
        value: String(option.ms),
        label: option.label,
      })),
    [],
  );

  const handleDeleteTier = (tier: RoutingTier) => {
    const removed = deleteRoutingTier(tier.id);
    if (!removed) return;
    notify({
      message: `Removed tier ${removed.deleted.name}.`,
      action: {
        label: "Undo",
        onSelect: () => restoreRoutingTier(removed.deleted, removed.index),
      },
    });
  };

  const handleRemoveEntry = (tierId: string, entryId: string, label: string) => {
    const removed = removeTierEntry(tierId, entryId);
    if (!removed) return;
    notify({
      message: `Removed ${label} from tier.`,
      action: {
        label: "Undo",
        onSelect: () => restoreTierEntry(removed.tierId, removed.entry, removed.index),
      },
    });
  };

  const handleResetDefaults = () => {
    void confirm({
      title: "Reset model routing?",
      what: "This turns automatic model routing off and restores the original tiers and fallback steps on this computer.",
      confirmLabel: "Reset",
      onConfirm: () => {
        resetModelRoutingConfig(true);
      },
    });
  };

  const stepReorderScope = useId();
  const movableSteps = config.steps.filter((step) => !ROUTING_STEP_META[step.id].pinnedLast);
  const pinnedSteps = config.steps.filter((step) => ROUTING_STEP_META[step.id].pinnedLast);
  const movableStepIds = movableSteps.map((step) => step.id);
  const moveStep = (id: string, target: string, after: boolean) =>
    reorderRoutingSteps(reorderIds(movableStepIds, [id], target, after) as RoutingStepId[]);
  const stepReorder = usePointerReorder<HTMLDivElement>({
    scope: stepReorderScope,
    axis: "y",
    getDrag: (id) => {
      const meta = ROUTING_STEP_META[id as RoutingStepId];
      return meta ? { id, label: meta.label } : null;
    },
    onDrop: (drag, target, after) => moveStep(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const target = movableStepIds[movableStepIds.indexOf(id as RoutingStepId) + direction];
      if (target) moveStep(id, target, direction === 1);
    },
  });

  if (!loaded) {
    return (
      <Section title="Model routing">
        <Row label="Model routing">
          <PaneLoading label="Model routing" row />
        </Row>
      </Section>
    );
  }

  return (
    <>
      <Section
        title="Model routing"
        description="Choose what Misty tries on this computer when a usage limit or provider error stops a turn: another signed-in account, the next model in a tier, waiting for the limit to reset, or notifying you."
      >
        <Row
          label="Automatic model routing"
          description="Turning this off stops new automatic switches. Chats set to Wait it out here can still wait for a limit reset."
        >
          <Switch
            aria-label="Automatic model routing"
            checked={config.enabled}
            onCheckedChange={setModelRoutingEnabled}
          />
        </Row>

        <Row
          label="Maximum wait for limit reset"
          description="Longest time a thread waits automatically when the provider reports a reset time (up to 7 days)."
        >
          <OptionSelect
            aria-label="Maximum wait for limit reset"
            value={String(config.maxWaitMs)}
            options={waitCapOptions}
            onValueChange={(value) => setMaxWaitMs(Number(value))}
          />
        </Row>

        <Row
          label="When the original limit resets"
          description="Choose whether Misty asks, switches back automatically, or stays on the fallback account or model."
        >
          <ChoiceGroup
            label="When the original limit resets"
            value={config.switchBack}
            options={SWITCH_BACK_OPTIONS}
            onChange={(value) => setSwitchBackPolicy(value)}
          />
        </Row>
      </Section>

      <Section
        title="Try these in order"
        description="Misty works from top to bottom and gives you 15 seconds to cancel before switching or starting a wait."
      >
        <div {...stepReorder} className="flex flex-col">
          {movableSteps.map((step, index) => {
            const meta = ROUTING_STEP_META[step.id];
            return (
              <div key={step.id} data-reorder-item={step.id}>
                <ListRow
                  data-reorder-handle=""
                  data-reorder-preview=""
                  className="cursor-grab active:cursor-grabbing"
                  leading={GripVertical}
                  label={`${index + 1}. ${meta.label}`}
                  description={meta.description}
                  badge={
                    step.id === "wait_for_reset" ? (
                      <Badge variant="outline">Up to {formatWaitCapLabel(config.maxWaitMs)}</Badge>
                    ) : undefined
                  }
                  trailing={
                    <span data-reorder-ignore="">
                      <Switch
                        aria-label={meta.label}
                        checked={step.enabled}
                        onCheckedChange={(next) => toggleRoutingStep(step.id, next)}
                      />
                    </span>
                  }
                />
              </div>
            );
          })}
        </div>
        {pinnedSteps.map((step, offset) => {
          const meta = ROUTING_STEP_META[step.id];
          return (
            <ListRow
              key={step.id}
              label={`${movableSteps.length + offset + 1}. ${meta.label}`}
              description={meta.description}
              trailing={
                <Switch
                  aria-label={meta.label}
                  checked={step.enabled}
                  disabled
                  onCheckedChange={(next) => toggleRoutingStep(step.id, next)}
                />
              }
            />
          );
        })}
      </Section>

      <Section
        title="Tiers"
        description="Lists of equivalent models Misty can switch between. Models are tried from top to bottom."
        action={{
          label: "New tier",
          icon: Plus,
          showLabel: true,
          onSelect: () => setTierDialog({ mode: "create" }),
        }}
      >
        <Row
          label="If a model is not in any tier"
          description="Fallback tier used when the active chat model does not match any tier above."
        >
          <OptionSelect
            aria-label="Fallback tier"
            value={config.fallbackTierId ?? NO_FALLBACK_TIER}
            options={fallbackTierOptions}
            onValueChange={(value) => setFallbackTierId(value === NO_FALLBACK_TIER ? null : value)}
          />
        </Row>
        {config.tiers.length > 8 ? (
          <Row label="Find a tier">
            <SearchField
              value={tierQuery}
              onChange={(event) => setTierQuery(event.target.value)}
              onClear={() => setTierQuery("")}
              placeholder="Filter tiers"
            />
          </Row>
        ) : null}
        {visibleTiers.length === 0 && tierQuery.trim() ? (
          <EmptyState inline title="No matching tiers" />
        ) : null}
      </Section>

      {visibleTiers.map((tier, tierIndex) => (
        <ModelRoutingTierGroup
          key={tier.id}
          tier={tier}
          tierIndex={tierIndex}
          totalTiers={visibleTiers.length}
          installedEngineIds={installedEngineIds}
          modelsByEngine={modelsByEngine}
          onAddModel={setEntryDialogTierId}
          onRename={(item) =>
            setTierDialog({
              mode: "rename",
              tierId: item.id,
              currentName: item.name,
            })
          }
          onDeleteTier={handleDeleteTier}
          onRemoveEntry={handleRemoveEntry}
        />
      ))}

      <Section title="Test and reset">
        <Row
          label="Test a model"
          description="Probe live CLI readiness and latency on this computer, and preview which fallback step Misty would take."
          stacked
        >
          <ModelRoutingTester
            config={config}
            engineOptions={engineSelectOptions}
            modelsByEngine={modelsByEngine}
            profilesByEngine={profilesByEngine}
          />
        </Row>

        <Row
          label="Reset model routing"
          description="Turn model routing off and restore the default tiers and fallback steps."
        >
          <Button variant="danger" onClick={handleResetDefaults}>
            Reset
          </Button>
        </Row>
      </Section>

      <TierNameDialog dialog={tierDialog} onClose={() => setTierDialog(null)} />
      <AddTierEntryDialog
        tierId={entryDialogTierId}
        defaultEngine={defaultEntryEngine}
        engineOptions={engineSelectOptions}
        modelsByEngine={modelsByEngine}
        onClose={() => setEntryDialogTierId(null)}
      />
      {confirmDialog}
    </>
  );
}

export default ModelRoutingSection;
