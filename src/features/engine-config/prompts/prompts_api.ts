// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { invoke } from "@/native/invoke";

export type PromptScope = "workspace" | "global";

export interface CustomPromptEntry {
  name: string;
  path: string;
  description?: string | null;
  argumentHint?: string | null;
  content: string;
  scope: PromptScope;
}

export interface PromptInput {
  name: string;
  description?: string;
  argumentHint?: string;
  content: string;
}

export const listPrompts = (folder: string) =>
  invoke<CustomPromptEntry[]>("engine_prompts_list", { path: folder });

export const createPromptFile = (folder: string, scope: PromptScope, input: PromptInput) =>
  invoke<CustomPromptEntry>("engine_prompts_create", {
    path: folder,
    scope,
    name: input.name,
    description: input.description ?? null,
    argumentHint: input.argumentHint ?? null,
    content: input.content,
  });
