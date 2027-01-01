import { useEffect, useState, useLayoutEffect, useRef } from "react";
import {
  AgentLogo,
  Badge,
  ChoiceGroup,
  PropertyList,
  SettingsRow,
  SettingsSection,
  Switch,
  type PropertyListItem,
} from "@misty-ui/desktop";
import { extensionPlace, verdictBadges } from "@misty/agent-kit/extensions/extensionItems";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import { hasTauriInternals } from "@shared/platform/tauri";
import { ExtensionToolsSection } from "./ExtensionToolsSection";
import { kindLabel, type BotOption, type UnifiedExtensionItem } from "./extensionItems";
import {
  BOT_SCOPE_ALL,
  botSkillScope,
  isSkillAssignedToBot,
  toggleBotInSkillScope,
  type BotSkillScope,
  type SkillContentView,
} from "./skillManagement";
import { SkillInstructions } from "./SkillInstructions";

const botScopeOptions: { value: BotSkillScope; label: string }[] = [
  { value: "off", label: "Off" },
  { value: "all", label: "All bots" },
  { value: "specific", label: "Specific bots" },
];

function details(item: UnifiedExtensionItem): PropertyListItem[] {
  const facts: PropertyListItem[] = [{ label: "Type", value: kindLabel(item.kind) }];
  if (item.version) facts.push({ label: "Version", value: item.version });
  facts.push({ label: "Source", value: item.source });
  if (item.securityVerdict) {
    const { label, tone } = verdictBadges[item.securityVerdict];
    facts.push({ label: "Scan", value: <Badge tone={tone}>{label}</Badge> });
  }
  const place = extensionPlace(item);
  if (place) facts.push(place);
  return facts;
}

export interface ExtensionDetailsProps {
  item: UnifiedExtensionItem;
  bots: readonly BotOption[];
  busy?: boolean;
  /** The computer it is on can't be asked now, so it is only shown. */
  readOnly?: boolean;
  onToggleEngine?: (engineId: string, enabled: boolean) => void;
  onToggleBot?: (botId: string, enabled: boolean) => void;
  onSetSkillBots?: (bots: string[]) => void;
  onReadContent?: (extensionId: string) => Promise<SkillContentView>;
}

/** What an extension is and who may use it, in its dialog and in the docked panel. */
export function ExtensionDetails({
  item,
  bots,
  busy,
  readOnly,
  onToggleEngine,
  onToggleBot,
  onSetSkillBots,
  onReadContent,
}: ExtensionDetailsProps) {
  const [pickingSpecificBots, setPickingSpecificBots] = useState(false);

  const isSkill = item.kind === "skill";
  const isMcp = item.kind === "mcp";
  const showDirectTools =
    isMcp &&
    item.installed &&
    !readOnly &&
    hasTauriInternals() &&
    (Boolean(item.connected && item.url) || item.id.startsWith("local-mcp:"));
  const latestBots = useRef(item.enabledBots);
  useLayoutEffect(() => {
    latestBots.current = item.enabledBots;
  });
  useEffect(() => {
    setPickingSpecificBots(botSkillScope(latestBots.current) === "specific");
  }, [item.id]);

  const currentSkillScope = botSkillScope(item.enabledBots);
  const shownSkillScope: BotSkillScope =
    currentSkillScope === "all"
      ? "all"
      : currentSkillScope === "specific" || pickingSpecificBots
        ? "specific"
        : "off";

  const handleSkillScopeChange = (next: BotSkillScope) => {
    if (!onSetSkillBots) return;
    if (next === "off") {
      setPickingSpecificBots(false);
      onSetSkillBots([]);
    } else if (next === "all") {
      setPickingSpecificBots(false);
      onSetSkillBots([BOT_SCOPE_ALL]);
    } else {
      setPickingSpecificBots(true);
      if (currentSkillScope === "all") {
        onSetSkillBots(bots.map((bot) => bot.id));
      }
    }
  };

  return (
    <>
      <PropertyList layout="info" label={`About ${item.name}`} items={details(item)} />

      {isSkill ? (
        <SkillInstructions
          item={item}
          busy={busy}
          readOnly={readOnly}
          onReadContent={onReadContent}
        />
      ) : null}

      {showDirectTools ? <ExtensionToolsSection item={item} /> : null}

      {item.installed && onToggleEngine ? (
        <SettingsSection title="Enabled for engines">
          {OFFERED_ENGINES.map((engine) => (
            <SettingsRow
              key={engine}
              leading={<AgentLogo agent={engine} />}
              label={ENGINE_NAMES[engine]}
              compact
            >
              <Switch
                aria-label={`Enable ${item.name} for ${ENGINE_NAMES[engine]}`}
                checked={item.enabledEngines.includes(engine)}
                disabled={readOnly}
                onCheckedChange={(next) => onToggleEngine(engine, next)}
              />
            </SettingsRow>
          ))}
        </SettingsSection>
      ) : null}

      {item.installed && isSkill && bots.length > 0 && (onSetSkillBots || onToggleBot) ? (
        <SettingsSection title="Bots" description="Choose which Bots can use this skill.">
          {onSetSkillBots ? (
            <SettingsRow label="Applies to" stacked>
              <ChoiceGroup<BotSkillScope>
                label="Bots that can use this skill"
                value={shownSkillScope}
                disabled={readOnly}
                options={botScopeOptions}
                onChange={handleSkillScopeChange}
              />
            </SettingsRow>
          ) : null}
          {shownSkillScope === "specific" || !onSetSkillBots
            ? bots.map((bot) => (
                <SettingsRow key={bot.id} label={bot.name} compact>
                  <Switch
                    aria-label={`Enable ${item.name} for ${bot.name}`}
                    checked={isSkillAssignedToBot(item.enabledBots, bot.id)}
                    disabled={readOnly}
                    onCheckedChange={(next) => {
                      if (onSetSkillBots) {
                        onSetSkillBots(
                          toggleBotInSkillScope(
                            item.enabledBots,
                            bot.id,
                            next,
                            bots.map((entry) => entry.id),
                          ),
                        );
                      } else {
                        onToggleBot?.(bot.id, next);
                      }
                    }}
                  />
                </SettingsRow>
              ))
            : null}
        </SettingsSection>
      ) : null}

      {item.installed && !isSkill && onToggleBot && bots.length > 0 ? (
        <SettingsSection
          title="Enabled for bots"
          description={
            isMcp
              ? "Allowing a Bot to use an MCP service updates its signed card and asks for confirmation."
              : undefined
          }
        >
          {bots.map((bot) => (
            <SettingsRow key={bot.id} label={bot.name} compact>
              <Switch
                aria-label={`Enable ${item.name} for ${bot.name}`}
                checked={item.enabledBots.includes(bot.id)}
                disabled={readOnly || busy}
                onCheckedChange={(next) => onToggleBot(bot.id, next)}
              />
            </SettingsRow>
          ))}
        </SettingsSection>
      ) : null}
    </>
  );
}
