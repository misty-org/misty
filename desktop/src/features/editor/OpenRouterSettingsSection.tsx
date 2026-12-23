import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import {
  IconButton,
  OptionSelect,
  SecretField,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  CURATED_OPENROUTER_MODELS,
  openRouterClearKey,
  openRouterModels,
  openRouterSetKey,
  openRouterSpending,
  openRouterStatus,
  useEditorAiSettings,
  type OpenRouterModel,
  type OpenRouterSpending,
} from "./editor_ai_settings";

function formatUsd(amount: number): string {
  return `$${amount.toFixed(4)}`;
}

/**
 * Settings section for OpenRouter API key, spending, per-feature models, and toggles for Editor
 * inline edit and autocomplete.
 */
export function OpenRouterSettingsSection() {
  const settings = useEditorAiSettings((s) => s.value);
  const setSettings = useEditorAiSettings((s) => s.set);

  const [hasKey, setHasKey] = useState<boolean | null>(hasTauriInternals() ? null : false);
  const [spending, setSpending] = useState<OpenRouterSpending | null>(null);
  const [loadingSpending, setLoadingSpending] = useState(false);
  const [models, setModels] = useState<OpenRouterModel[]>([]);

  const loadSpending = useCallback(async () => {
    if (!hasTauriInternals()) return;
    setLoadingSpending(true);
    try {
      setSpending(await openRouterSpending());
    } catch {
      setSpending(null);
    } finally {
      setLoadingSpending(false);
    }
  }, []);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    void openRouterStatus()
      .then((status) => setHasKey(status.hasKey))
      .catch(() => undefined);
  }, []);

  // Nothing goes to OpenRouter before there is a key.
  useEffect(() => {
    if (!hasKey || !hasTauriInternals()) return;
    void loadSpending();
    void openRouterModels()
      .then(setModels)
      .catch(() => undefined);
  }, [hasKey, loadSpending]);

  const modelOptions = useMemo(() => {
    const seen = new Set<string>();
    const options: { value: string; label: string }[] = [];
    for (const item of CURATED_OPENROUTER_MODELS) {
      seen.add(item.id);
      options.push({ value: item.id, label: item.name });
    }
    for (const item of models) {
      if (seen.has(item.id)) continue;
      seen.add(item.id);
      options.push({ value: item.id, label: item.name });
    }
    for (const active of [settings.inlineEditModel, settings.autocompleteModel]) {
      if (active && !seen.has(active)) {
        seen.add(active);
        options.push({ value: active, label: active });
      }
    }
    return options;
  }, [models, settings.autocompleteModel, settings.inlineEditModel]);

  const saveKey = async (value: string) => {
    const next = await openRouterSetKey(value.trim());
    // Another key has its own spending and models.
    if (next.hasKey && hasKey) void loadSpending();
    setHasKey(next.hasKey);
    notify({ message: "Saved OpenRouter API key on this computer." });
  };

  const clearKey = async () => {
    await openRouterClearKey();
    setHasKey(false);
    setSpending(null);
    setModels([]);
    notify({ message: "Removed OpenRouter API key." });
  };

  const spendingSummary = !hasKey
    ? "No key configured"
    : spending
      ? spending.limitRemaining !== null
        ? `${formatUsd(spending.usage)} used, ${formatUsd(spending.limitRemaining)} remaining`
        : `${formatUsd(spending.usage)} used`
      : "Unavailable";

  return (
    <SettingsSection
      title="OpenRouter (AI in code)"
      description="Requests go straight from this computer to OpenRouter using providers that do not collect code. Files that may hold secrets, like .env, are never sent."
    >
      <SettingsRow
        label="OpenRouter API key"
        description={
          hasKey
            ? "Stored in this computer’s secret store. Never syncs."
            : "Paste a key to enable OpenRouter inline edit and autocomplete. Stays on this computer."
        }
      >
        <SecretField
          label="OpenRouter API key"
          saved={hasKey}
          placeholder="sk-or-v1-…"
          onSave={saveKey}
          onRemove={clearKey}
        />
      </SettingsRow>
      <SettingsRow label="Spending" description="Current OpenRouter usage for this API key.">
        <div className="flex items-center gap-2">
          <Text size="meta" tone="muted">
            {spendingSummary}
          </Text>
          {hasKey ? (
            <IconButton
              label="Refresh OpenRouter spending"
              disabled={loadingSpending}
              onClick={() => void loadSpending()}
            >
              <RefreshCw />
            </IconButton>
          ) : null}
        </div>
      </SettingsRow>
      <SettingsRow
        label="Inline edit"
        description="Edit selected code with Cmd+I. Falls back to your own agent when no OpenRouter key is set."
      >
        <Switch
          checked={settings.inlineEditEnabled}
          onCheckedChange={(checked) =>
            setSettings((prev) => ({ ...prev, inlineEditEnabled: checked }))
          }
        />
      </SettingsRow>
      <SettingsRow
        label="Inline edit model"
        description="OpenRouter model used when editing a selection in place."
        sub
        disabled={!settings.inlineEditEnabled || !hasKey}
      >
        <OptionSelect
          aria-label="Inline edit model"
          value={settings.inlineEditModel}
          onValueChange={(value) => setSettings((prev) => ({ ...prev, inlineEditModel: value }))}
          options={modelOptions}
          disabled={!settings.inlineEditEnabled || !hasKey}
        />
      </SettingsRow>
      <SettingsRow
        label="Autocomplete"
        description="Show inline grey suggestions as you type. Starts off and requires an OpenRouter key."
      >
        <Switch
          checked={settings.autocompleteEnabled}
          disabled={!hasKey && !settings.autocompleteEnabled}
          onCheckedChange={(checked) =>
            setSettings((prev) => ({ ...prev, autocompleteEnabled: checked }))
          }
        />
      </SettingsRow>
      <SettingsRow
        label="Autocomplete model"
        description="Fast OpenRouter model used for inline ghost-text completions."
        sub
        disabled={!settings.autocompleteEnabled || !hasKey}
      >
        <OptionSelect
          aria-label="Autocomplete model"
          value={settings.autocompleteModel}
          onValueChange={(value) => setSettings((prev) => ({ ...prev, autocompleteModel: value }))}
          options={modelOptions}
          disabled={!settings.autocompleteEnabled || !hasKey}
        />
      </SettingsRow>
    </SettingsSection>
  );
}
