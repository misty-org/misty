import { ExternalLink } from "lucide-react";
import { useModelStore, type ModelView } from "@/features/models";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  Button,
  CatalogNames,
  MenuItem,
  SettingsRow,
  SettingsSection,
  StoreInfo,
  StoreSheet,
  StoreSheetSection,
  Text,
  useConfirmDelete,
  type StoreFact,
} from "@misty/ui";
import { modelAction, modelKind, stopUsingModel, useExploreModels } from "./explore_models";
import { ModelLogo } from "./ExploreModels";
import { gigabytes, languageName } from "./ExploreSpeechParts";
import { ActionButton } from "./ListingRows";

const purpose = {
  text: "For searching your files by what they mean",
  picture: "For finding photos by words and naming what they show",
  captions: "For describing your pictures in a sentence, so search finds them",
  faces: "For finding the people in your pictures, once you turn it on",
} as const;

function languagesFact(languages: readonly string[]) {
  if (languages.includes("*")) return "Any";
  if (languages.length === 1) return languageName(languages[0]);
  return String(languages.length);
}

export function ModelSheet({ id, onClose }: { id: string; onClose: () => void }) {
  const { models } = useExploreModels();
  const model = models?.find((one) => one.id === id);
  return model ? <ModelDetails model={model} onClose={onClose} /> : null;
}

function ModelDetails({ model, onClose }: { model: ModelView; onClose: () => void }) {
  const { stateOf } = useExploreModels();
  const { coming, downloading, failure } = stateOf(model);
  const action = modelAction(model, downloading, coming);
  const { confirm, dialog } = useConfirmDelete();
  const everyLanguage = model.languages.includes("*");
  const memory = `${gigabytes(model.memoryMb)} of memory while working`;
  const facts: StoreFact[] = [
    { label: "Size", value: gigabytes(model.diskMb) },
    { label: "License", value: model.license },
    ...(model.languages.length
      ? [{ label: "Languages", value: languagesFact(model.languages) }]
      : []),
    { label: "Memory", value: gigabytes(model.memoryMb) },
  ];
  const remove = () =>
    void confirm({
      title: `Remove ${model.name}?`,
      what: `${model.name} is deleted from this computer. You can get it again here.`,
      confirmLabel: "Remove",
      onConfirm: () => useModelStore.getState().remove(model.id),
    });
  return (
    <StoreSheet
      open
      onOpenChange={(open) => !open && onClose()}
      logo={<ModelLogo model={model} size="sheet" />}
      title={model.name}
      maker={model.maker}
      action={<ActionButton action={action} size="md" label={model.name} />}
      menu={
        <MenuItem
          icon={ExternalLink}
          label="Open website"
          onSelect={() => void openExternalLink(model.source)}
        />
      }
      facts={facts}
    >
      {model.description || failure ? (
        <Text as="p" size="body" wrap className="m-0">
          {failure ?? model.description}
        </Text>
      ) : null}
      {model.languages.length > 1 && !everyLanguage ? (
        <StoreSheetSection title="Languages">
          <CatalogNames names={model.languages.map(languageName)} />
        </StoreSheetSection>
      ) : null}
      {model.installed ? (
        <SettingsSection title="On this computer">
          <SettingsRow
            label={model.inUse ? "In use" : "Downloaded"}
            description={`${purpose[model.group]}, ${memory}`}
          >
            {model.inUse ? (
              <Button size="sm" onClick={() => void stopUsingModel(model)}>
                Stop using
              </Button>
            ) : null}
          </SettingsRow>
        </SettingsSection>
      ) : null}
      <StoreSheetSection title="Information">
        <StoreInfo
          items={[
            { label: "Kind", value: modelKind(model.group) },
            { label: "Made by", value: model.maker },
            { label: "License", value: model.license },
            { label: "Source", value: model.source },
            { label: "Runs on", value: "This computer" },
          ]}
        />
      </StoreSheetSection>
      {model.installed ? (
        <div>
          <Button variant="danger" onClick={remove}>
            Remove
          </Button>
        </div>
      ) : null}
      {dialog}
    </StoreSheet>
  );
}
