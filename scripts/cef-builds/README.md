# `misty-org/cef-builds` Fork Template

Misty embeds Chromium Embedded Framework (CEF) built with Chrome's media codecs (`H.264`, `AAC`, `HEVC`, `AC-3`/`E-AC-3`) and Widevine CDM hooks across all six desktop targets (`macosarm64`, `macosx64`, `windows64`, `windowsarm64`, `linux64`, `linuxarm64`).

## Setup

1. Fork [`anomalyco/cef-builds`](https://github.com/anomalyco/cef-builds) to `misty-org/cef-builds`.
2. Copy `build-misty-cef.yml` into `.github/workflows/build-misty-cef.yml` and `generate-index.mjs` into `scripts/generate-index.mjs` in the fork.
3. Run the **Build Misty CEF** workflow with the exact CEF version pinned by Misty's `cef` crate (e.g., `158.0.7+g8900448+chromium-158.0.8127.108`).
4. Once the GitHub Release publishes, update `scripts/cef_manifest.json` in `misty` with the release URLs and `.sha256` digests (or set `CEF_DOWNLOAD_URL` to the published `index.json` base URL).

## Extra GN Flags Applied

On top of `anomalyco/cef-builds` defaults (`is_official_build=true proprietary_codecs=true ffmpeg_branding=Chrome enable_widevine=true enable_cdm_host_verification=true enable_cdm_storage_id=true optimize_webui=true`):

```text
enable_platform_hevc=true enable_hevc_parser_and_hw_decoder=true enable_platform_ac3_eac3_audio=true
```
