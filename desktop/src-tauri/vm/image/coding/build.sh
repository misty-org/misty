#!/usr/bin/env bash
# Builds the small Linux computer that a Build chat works in, as one file for each kind of processor, and writes its size and
# hash into coding/image.json next to this script. The app downloads the file from the address there and refuses it
# when the hash is another one. Uploading it, and writing the address, is a step a person does.
#
#   coding/build.sh                for this computer's processor
#   coding/build.sh arm64 amd64    for both
#
# Needs Docker. DEBIAN_DAY=20261228T000000Z takes that day's packages from Debian's archive, so that the same image can
# be built again later.
set -euo pipefail
command -v docker >/dev/null || { echo "Install Docker first." >&2; exit 1; }
coding="$(cd "$(dirname "$0")" && pwd)"
source="$(dirname "$coding")"
target="$(cd "$source/../.." && pwd)/target/coding-image"
mkdir -p "$target"

if [ $# -eq 0 ]; then
  case "$(uname -m)" in
    arm64 | aarch64) set -- arm64 ;;
    *) set -- amd64 ;;
  esac
fi
# Docker's standard builder can't write this kind of file, so BuildKit runs in a container of its own. It is only stopped
# at the end, because the next build goes faster with what it kept: docker buildx rm misty-coding-image removes it.
builder=misty-coding-image
docker buildx inspect "$builder" >/dev/null 2>&1 \
  || docker buildx create --name "$builder" --driver docker-container >/dev/null
trap 'docker buildx stop "$builder" >/dev/null 2>&1 || true' EXIT

reference="$(node -p 'require(process.argv[1]).reference' "$coding/image.json")"
for arch in "$@"; do
  case "$arch" in
    arm64) name=arm64 ;;
    amd64) name=x86_64 ;;
    *) echo "There is no image for $arch." >&2; exit 1 ;;
  esac
  file="$target/misty-coding-${reference##*:}-$name.tar"
  docker buildx build --builder "$builder" --platform "linux/$arch" --build-arg "DEBIAN_DAY=${DEBIAN_DAY:-}" --provenance=false --file "$coding/Dockerfile" \
    --output "type=oci,dest=$file,name=$reference" "$source"
  node - "$coding/image.json" "$file" "$name" <<'NODE'
const { createHash } = require('node:crypto')
const { readFileSync, createReadStream, statSync, writeFileSync } = require('node:fs')
const [manifest, file, name] = process.argv.slice(2)
const hash = createHash('sha256')
createReadStream(file)
  .on('data', (part) => hash.update(part))
  .on('end', () => {
    const image = JSON.parse(readFileSync(manifest, 'utf8'))
    image.files[name] = { ...image.files[name], sha256: hash.digest('hex'), bytes: statSync(file).size }
    writeFileSync(manifest, `${JSON.stringify(image, null, 2)}\n`)
    console.log(`${file}\n  ${image.files[name].bytes} bytes, sha256 ${image.files[name].sha256}`)
  })
NODE
done
