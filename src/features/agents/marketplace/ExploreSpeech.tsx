import { openSettings } from "@/features/settings";
import { personLanguages, rankHearing, type HearingModelView } from "@/features/voice";
import { Button, StoreCard, StoreCards, StoreSection, StoreSkeleton, Text } from "@misty/ui";
import { inUseFirst, useExploreModels } from "./explore_models";
import { ModelCard } from "./ExploreModels";
import { useExploreNav } from "./explore_view";
import { ActionButton } from "./ListingRows";
import { MakerTile, pluginMaker } from "./PluginMaker";
import {
  accuracyWords,
  gigabytes,
  hearingAction,
  languageName,
  languagesLine,
  SpeechFailed,
  useSpeech,
} from "./ExploreSpeechParts";

export function HearingCard({ model, current }: { model: HearingModelView; current: string }) {
  const nav = useExploreNav();
  const { stateOf } = useSpeech();
  const { coming, downloading, failure } = stateOf(model);
  const inUse = model.installed && model.id === current;
  return (
    <StoreCard
      logo={
        <MakerTile
          maker={pluginMaker({ author: model.maker, link: model.source })}
          name={model.name}
        />
      }
      title={model.name}
      state={inUse ? "on" : undefined}
      line={
        failure ??
        (inUse
          ? `In use, ${gigabytes(model.disk_mb)}`
          : `${languagesLine(model)}, ${accuracyWords[model.accuracy].toLowerCase()} accuracy, ${gigabytes(model.disk_mb)}`)
      }
      action={
        <ActionButton
          action={hearingAction(model, current, downloading, coming)}
          label={model.name}
        />
      }
      onOpen={() => nav.open({ kind: "hearing", id: model.id })}
    />
  );
}

function Voices() {
  const { models } = useExploreModels();
  if (!models) return <StoreSkeleton label="Voices" look="cards" items={1} />;
  const listed = inUseFirst(models.filter((model) => model.group === "voice"));
  if (!listed.length) return null;
  return (
    <StoreSection title="Voices">
      <StoreCards label="Voices">
        {listed.map((model) => (
          <ModelCard key={model.id} model={model} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}

export function SpeechPage() {
  const { catalog, error, settings } = useSpeech();
  if (!catalog)
    return error ? (
      <SpeechFailed error={error} />
    ) : (
      <StoreSkeleton label="Hearing" look="cards" items={4} />
    );
  const languages = personLanguages();
  const current = catalog.hearing.find((model) => model.id === settings.hearingModel);
  const ranked = [
    ...(current ? [current] : []),
    ...rankHearing(catalog.hearing, languages, catalog.machine).filter(
      (model) => model.id !== current?.id,
    ),
  ];
  const hearing = [...ranked, ...catalog.hearing.filter((model) => !ranked.includes(model))];
  const said = languages.map(languageName).join(" and ");
  return (
    <>
      <StoreSection
        title="Hearing"
        detail={said ? `Picked for ${said}` : undefined}
        action={
          <Button size="sm" onClick={() => openSettings("voice")}>
            Languages
          </Button>
        }
      >
        <StoreCards label="Hearing models">
          {hearing.map((model) => (
            <HearingCard key={model.id} model={model} current={settings.hearingModel} />
          ))}
        </StoreCards>
      </StoreSection>
      <Voices />
      <Text as="p" size="meta" tone="muted" wrap className="m-0">
        Speech runs on this computer. Nothing you say leaves it.
      </Text>
    </>
  );
}
