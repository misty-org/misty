import {
  BOT_SPRITES,
  BotIcon,
  ChoiceTile,
  Field,
  FieldError,
  Input,
  OptionSelect,
  Textarea,
  type BotSpriteVariant,
  type SelectOption,
} from "@misty/ui";

const PROVIDER_OPTIONS: SelectOption[] = [
  { value: "claude", label: "Claude" },
  { value: "codex", label: "Codex" },
];

export function BotDescribeFields({
  name,
  onNameChange,
  jobText,
  onJobTextChange,
  provider,
  onProviderChange,
  usualSpaceId,
  spaceOptions,
  onUsualSpaceChange,
  defaultDeviceId,
  deviceOptions,
  onDefaultDeviceChange,
  model,
  onModelChange,
  avatar,
  onAvatarChange,
  formError,
}: {
  name: string;
  onNameChange: (value: string) => void;
  jobText: string;
  onJobTextChange: (value: string) => void;
  provider: string;
  onProviderChange: (value: string) => void;
  usualSpaceId: string;
  spaceOptions: SelectOption[];
  onUsualSpaceChange: (value: string) => void;
  defaultDeviceId: string;
  deviceOptions: SelectOption[];
  onDefaultDeviceChange: (value: string) => void;
  model: string;
  onModelChange: (value: string) => void;
  avatar: BotSpriteVariant["id"];
  onAvatarChange: (id: BotSpriteVariant["id"]) => void;
  formError: string | null;
}) {
  return (
    <>
      <Field label="Name">
        <Input
          placeholder="Release Assistant"
          value={name}
          onChange={(e) => onNameChange(e.target.value)}
        />
      </Field>
      <Field label="Job">
        <Textarea
          rows={3}
          placeholder="Tell this Bot what it should do in plain words."
          value={jobText}
          onChange={(e) => onJobTextChange(e.target.value)}
        />
      </Field>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Engine">
          <OptionSelect
            aria-label="Engine"
            value={provider}
            options={PROVIDER_OPTIONS}
            onValueChange={onProviderChange}
          />
        </Field>
        <Field label="Usual Space">
          <OptionSelect
            aria-label="Usual Space"
            value={usualSpaceId}
            options={spaceOptions}
            onValueChange={onUsualSpaceChange}
          />
        </Field>
      </div>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <Field label="Default computer">
          <OptionSelect
            aria-label="Default computer"
            value={defaultDeviceId}
            options={deviceOptions}
            onValueChange={onDefaultDeviceChange}
          />
        </Field>
        <Field label="Model (optional)">
          <Input
            placeholder="Engine default"
            value={model}
            onChange={(e) => onModelChange(e.target.value)}
          />
        </Field>
      </div>
      <Field label="Look">
        <div role="radiogroup" aria-label="Bot sprite" className="grid grid-cols-9 gap-2">
          {BOT_SPRITES.map((sprite) => {
            const selected = avatar === sprite.id;
            return (
              <ChoiceTile
                key={sprite.id}
                radio
                label={sprite.id.replace(/-/g, " ")}
                selected={selected}
                data-testid={`bot-sprite-option-${sprite.id}`}
                onSelect={() => onAvatarChange(sprite.id)}
              >
                <BotIcon
                  variant={sprite.id}
                  state={selected ? "working" : "idle"}
                  seed={sprite.id}
                  className="size-6"
                />
              </ChoiceTile>
            );
          })}
        </div>
      </Field>
      {formError ? <FieldError message={formError} /> : null}
    </>
  );
}
