// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

// Stored asset references. The document keeps what the upload returned (`Uploaded.url`); each
// viewer turns it into something it can show through the host's resolver, so no credential is
// ever written into the file.

let resolver: ((src: string) => string | null) | null = null;

/** The host's way from a stored reference to a URL this viewer can show (a blob or object URL). */
export function setAssetResolver(fn: ((src: string) => string | null) | null) {
  resolver = fn;
}

export function resolveAsset(src: string): string;
export function resolveAsset(src: string | null | undefined): string | null | undefined;
export function resolveAsset(src: string | null | undefined) {
  if (!src || !resolver) return src;
  return resolver(src) ?? src;
}
