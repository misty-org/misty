import { openSettings } from "@/features/settings";
import { personLanguages, rankHearing, type HearingModelView } from "@/features/voice";
import { Button, StoreCard, StoreCards, StoreSection, StoreSkeleton, Text } from "@misty/ui";
import { inUseFirst, useExploreModels } from "./explore_models";
import { ModelCard } from "./ExploreModels";
import { matching } from "./explore_index";
import { useExploreNav, useExploreQuery } from "./explore_view";
import { NoMatches } from "./NoMatches";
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
  const query = useExploreQuery();
  const { models } = useExploreModels();
  if (!models) return <StoreSkeleton label="Voices" look="cards" items={1} />;
  const listed = matching(
    inUseFirst(models.filter((model) => model.group === "voice")),
    query,
    (model) => [model.name, model.maker, model.description],
  );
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
  const query = useExploreQuery();
  const { models } = useExploreModels();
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
  const hearing = matching(
    [...ranked, ...catalog.hearing.filter((model) => !ranked.includes(model))],
    query,
    (model) => [model.name, model.maker, model.description],
  );
  const voices = matching(
    (models ?? []).filter((model) => model.group === "voice"),
    query,
    (model) => [model.name, model.maker, model.description],
  );
  if (query.trim() && !hearing.length && !voices.length) return <NoMatches query={query} />;
  const said = languages.map(languageName).join(" and ");
  return (
    <>
      {hearing.length ? (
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
      ) : null}
      <Voices />
      <Text as="p" size="meta" tone="muted" wrap className="m-0">
        Speech runs on this computer. Nothing you say leaves it.
      </Text>
    </>
  );
}
