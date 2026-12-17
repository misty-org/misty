// T3 Code ComposerFooterControls.tsx and ModelPickerContent.tsx (3230a8a3,
// MIT © 2026 T3 Tools Inc.). Preserve the user's selection order across CLIs.
import { registerModelShortcuts } from "@/features/shortcuts";
import { useEffect, useState } from "react";
import { Button, ModelPicker, PaneLoading, Text } from "@misty/ui";
import { comparisonOptions, type ProviderChoice } from "./comparison_providers";
import { selectProviders, type Comparison } from "./model_comparison";

export function ComparisonProviders({
  draft,
  onReview,
}: {
  draft: Comparison;
  onReview: (review: Comparison) => void;
}) {
  const [options, setOptions] = useState<ProviderChoice[]>();
  const [selected, setSelected] = useState<ProviderChoice[]>([]);
  const [error, setError] = useState("");
  useEffect(() => {
    let live = true;
    void comparisonOptions(draft).then(
      (items) => {
        if (live) setOptions(items);
      },
      () => {
        if (live) setError("Couldn’t verify local providers. Check your connection and try again.");
      },
    );
    return () => {
      live = false;
    };
  }, [draft]);
  if (error)
    return (
      <Text role="alert" tone="danger" wrap>
        {error}
      </Text>
    );
  if (!options) return <PaneLoading row label="Checking local models" />;
  if (new Set(options.map((option) => option.engine)).size < 2)
    return (
      <Text wrap role="status">
        This comparison requires Claude Code and Codex on this computer. Enable both CLIs and select
        this device for a private agent using each CLI in the same project.
      </Text>
    );
  const toggleModel = (key: string) => {
    const model = options.find((entry) => entry.key === key);
    if (!model) return;
    setSelected((current) => {
      const matchesModel = (choice: ProviderChoice) => choice.key === model.key;
      return current.some(matchesModel)
        ? current.filter((choice) => !matchesModel(choice))
        : [...current, model];
    });
  };
  const review = () => {
    try {
      onReview(selectProviders(draft, selected));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "Review the selection again.");
    }
  };
  return (
    <div className="grid gap-2">
      <Text size="control" wrap>
        Choose at least one model from each provider. Each uses its own private agent profile.
      </Text>
      <ModelPicker
        registerShortcuts={registerModelShortcuts}
        label="Comparison models"
        comparisonOnly
        models={options.map((choice) => ({
          value: choice.key,
          provider: choice.engine === "codex" ? "Codex" : "Claude Code",
          label: choice.name,
          efforts: [],
          keywords: [choice.id, choice.engine],
        }))}
        selectedModels={selected.map((choice) => choice.key)}
        value=""
        shown={selected.length ? selected.length + " selected" : "Choose models"}
        effort=""
        efforts={[]}
        effortLabel={(level) => level}
        effortFor={() => ""}
        onEffort={() => {}}
        onPick={toggleModel}
        onToggleModel={toggleModel}
      />
      {selected.map((choice) => (
        <Text key={choice.key} size="meta" wrap>
          {choice.name}
        </Text>
      ))}
      <Button
        variant="primary"
        disabled={new Set(selected.map((choice) => choice.engine)).size !== 2}
        onClick={review}
      >
        Review providers
      </Button>
    </div>
  );
}
