// Adapted from T3 Code apps/web/src/components/chat/composerModelMentions.ts
// at 3230a8a3. MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { useEffect, useMemo, useState } from "react";
import { engineModels, listEngines } from "@/features/agents/engines/engines_api";
import { invoke } from "@/native/invoke";
import { isMobileApp } from "@/shared/platform/mobile";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  collectComposerModelMentions,
  formatComposerModelMention,
  mentionSearchQueries,
  rankComposerModelMentions,
} from "./composer_model_mentions";

interface Candidate {
  driverKind: string;
  providerDisplayName: string;
  name: string;
  slug: string;
  reference: string;
}

// Match the installed CLI and channel checks in delegation_target. This is
// a prompt hint only. The run still validates permission mode and model.
async function localCandidates(current: () => boolean): Promise<Candidate[]> {
  const [engines, channels] = await Promise.all([
    listEngines(),
    invoke<{ engine: string; enabled: boolean }[]>("engine_channels_list"),
  ]);
  if (!current()) return [];
  const ready = engines.filter(
    (cli) =>
      cli.installed &&
      cli.supportsMcp &&
      channels.some((channel) => channel.engine === cli.id && channel.enabled),
  );
  const providers = await Promise.all(
    ready.map(async ({ id, name }) => {
      const models = await engineModels(id).catch(() => []);
      const options = new Map<string, Candidate>();
      for (const model of models) {
        const slug = model.id;
        // Only serialize a concrete, round-trippable local model ID. Never
        // include the channel config, display label, or a provider URL.
        if (
          slug === "default" ||
          containsReviewCredential(slug) ||
          containsReviewCredential(model.label || "") ||
          slug.includes("://") ||
          !/^[a-z0-9][a-z0-9._:/@+[\]~-]{0,199}$/i.test(slug)
        )
          continue;
        const reference = formatComposerModelMention(id, slug);
        if (collectComposerModelMentions(reference)[0]?.source !== reference) continue;
        options.set(slug, {
          driverKind: id,
          providerDisplayName: name,
          name: model.label || slug,
          slug,
          reference,
        });
      }
      return [...options.values()];
    }),
  );
  return providers.flat();
}

export function matchComposerModelItems(candidates: Candidate[], query: string) {
  return rankComposerModelMentions(candidates, query, (model) => model).map((model) => ({
    key: model.reference,
    icon: "model" as const,
    engine: model.driverKind,
    name: model.name,
    description: model.name === model.slug ? "" : model.slug,
    source: model.providerDisplayName,
    insert: model.reference + " ",
  }));
}

export function useModelMentions(query: string, scope?: string) {
  const eligible =
    !!scope &&
    query.length <= 256 &&
    mentionSearchQueries(query).length > 0 &&
    !isMobileApp() &&
    hasTauriInternals();
  const [loaded, setLoaded] = useState<{ scope: string; models: Candidate[] }>();
  useEffect(() => {
    if (!eligible || !scope) {
      setLoaded(undefined);
      return;
    }
    let revision = 0;
    const refresh = () => {
      const request = ++revision;
      const current = () => request === revision;
      setLoaded(undefined);
      void localCandidates(current)
        .catch(() => [])
        .then((models) => {
          if (current()) setLoaded({ scope, models });
        });
    };
    refresh();
    window.addEventListener("misty:engine-channels-changed", refresh);
    return () => {
      revision++;
      window.removeEventListener("misty:engine-channels-changed", refresh);
    };
  }, [eligible, scope]);
  const models = eligible && loaded?.scope === scope ? loaded?.models : undefined;
  return useMemo(
    () => ({
      pending: eligible && !models,
      matches: models ? matchComposerModelItems(models, query) : [],
    }),
    [eligible, models, query],
  );
}
