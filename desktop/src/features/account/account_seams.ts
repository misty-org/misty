import { createHooks, createPort } from "@/shared/lib/seams";

export const accountResets = createHooks<[previousAccountId: string | undefined]>();

export const deviceDataErasers = createHooks();

export const signOutSheetPort = createPort<() => void>("signOutSheet");
