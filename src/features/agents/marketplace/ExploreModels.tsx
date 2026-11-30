import { RefreshCw } from "lucide-react";
import { useModelStore, type ModelView } from "@/features/models";
import { ErrorState, StoreCard, StoreCards, StoreSection, StoreSkeleton, Text } from "@misty/ui";
import { useExploreNav } from "./explore_view";
import {
  inUseFirst,
  modelAction,
  modelGroups,
  modelLine,
  useExploreModels,
} from "./explore_models";
import { gigabytes } from "./ExploreSpeechParts";
import { ActionButton } from "./ListingRows";
import { MakerTile, pluginMaker } from "./PluginMaker";

export function ModelLogo({ model, size = "item" }: { model: ModelView; size?: "item" | "sheet" }) {
  return (
    <MakerTile
      maker={pluginMaker({ author: model.maker, link: model.source })}
      name={model.name}
      size={size}
    />
  );
}

export function ModelCard({ model }: { model: ModelView }) {
  const nav = useExploreNav();
  const { stateOf } = useExploreModels();
  const { coming, downloading, failure } = stateOf(model);
  return (
    <StoreCard
      logo={<ModelLogo model={model} />}
      title={model.name}
      state={model.installed ? (model.inUse ? "on" : "off") : undefined}
      line={failure ?? modelLine(model, gigabytes(model.diskMb))}
      action={<ActionButton action={modelAction(model, downloading, coming)} label={model.name} />}
      onOpen={() => nav.open({ kind: "model", id: model.id })}
    />
  );
}

function ModelsFailed({ error }: { error: string }) {
  return (
    <ErrorState
      inline
      title="Models couldn't load"
      line={error}
      action={{
        label: "Try again",
        icon: RefreshCw,
        variant: "secondary",
        onClick: () => void useModelStore.getState().load(),
      }}
    />
  );
}

export function ModelsPage() {
  const { models, error } = useExploreModels();
  if (!models)
    return error ? (
      <ModelsFailed error={error} />
    ) : (
      <StoreSkeleton label="Models" look="cards" items={2} />
    );
  return (
    <>
      {modelGroups.map(({ group, title }) => {
        const listed = inUseFirst(models.filter((model) => model.group === group));
        if (!listed.length) return null;
        return (
          <StoreSection key={group} title={title}>
            <StoreCards label={title}>
              {listed.map((model) => (
                <ModelCard key={model.id} model={model} />
              ))}
            </StoreCards>
          </StoreSection>
        );
      })}
      <Text as="p" size="meta" tone="muted" wrap className="m-0">
        These models run on this computer. Nothing they read leaves it.
      </Text>
    </>
  );
}

export function HeldModels() {
  const { models } = useExploreModels();
  const held = inUseFirst((models ?? []).filter((model) => model.installed));
  if (!held.length) return null;
  return (
    <StoreSection title="Models">
      <StoreCards label="Models on this computer">
        {held.map((model) => (
          <ModelCard key={model.id} model={model} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}
