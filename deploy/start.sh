#!/usr/bin/env bash
# The container's start. Its disk may start empty (it does on Cloudflare), so:
#   1. restore the database from R2 when R2 has a copy;
#   2. run Litestream, which streams every change back to R2, with the server as
#      its child: when the server stops, Litestream syncs once more and stops too.
#
# VOX_PET_ISSUER (vox.directory's URL) and VOX_PET_RESOURCE (this API's URL)
# name the sign-in tokens' issuer and audience. Needs VOX_PET_R2_BUCKET, VOX_PET_R2_ENDPOINT, LITESTREAM_ACCESS_KEY_ID and
# LITESTREAM_SECRET_ACCESS_KEY. VOX_PET_LOCAL=1 skips R2 (a local try of the image).
set -euo pipefail

export VOX_PET_DATA="${VOX_PET_DATA:-/var/lib/vox-pet}"
export VOX_PET_R2_PREFIX="${VOX_PET_R2_PREFIX:-vox-pet}"
BIN="${VOX_PET_BIN:-/opt/vox-pet/bin}"
CONFIG="${VOX_PET_LITESTREAM:-/opt/vox-pet/etc/litestream.yml}"
DB="$VOX_PET_DATA/pet.db"
SERVER=("$BIN/vox-pet" --listen "${VOX_PET_LISTEN:-0.0.0.0:7710}" --db "$DB"
  --issuer "${VOX_PET_ISSUER:-https://vox.directory}" --resource "${VOX_PET_RESOURCE:-https://vox.pet/v1}")

die() { echo "start: $*" >&2; exit 1; }
mkdir -p "$VOX_PET_DATA"

if [ -n "${VOX_PET_LOCAL:-}" ]; then
  echo "start: VOX_PET_LOCAL is set: no R2, the database is not kept"
  exec "${SERVER[@]}"
fi

for v in VOX_PET_R2_BUCKET VOX_PET_R2_ENDPOINT LITESTREAM_ACCESS_KEY_ID LITESTREAM_SECRET_ACCESS_KEY; do
  [ -n "${!v:-}" ] || die "$v isn't set"
done
[[ "$VOX_PET_R2_BUCKET" =~ ^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$ ]] || die "VOX_PET_R2_BUCKET isn't a bucket name"
[[ "$VOX_PET_R2_PREFIX" =~ ^[A-Za-z0-9._-]{1,100}$ ]] || die "VOX_PET_R2_PREFIX may hold letters, digits and . _ - only"
[[ "${VOX_PET_ISSUER:-https://x}" =~ ^https://[A-Za-z0-9.-]+$ ]] || die "VOX_PET_ISSUER must be https://<host>"
[[ "$VOX_PET_R2_ENDPOINT" =~ ^https://[A-Za-z0-9.-]+$ ]] || die "VOX_PET_R2_ENDPOINT must be https://<host>"

if [ ! -e "$DB" ]; then
  "$BIN/litestream" restore -if-replica-exists -o "$DB" \
    "s3://$VOX_PET_R2_BUCKET/$VOX_PET_R2_PREFIX/pet.db?endpoint=$VOX_PET_R2_ENDPOINT" \
    || die "restoring pet.db from R2 failed"
  if [ -e "$DB" ]; then echo "start: restored pet.db"; else echo "start: no copy in R2 yet: a new database"; fi
fi

# Litestream runs the server itself (one string, split on spaces): no path above holds one.
exec "$BIN/litestream" replicate -config "$CONFIG" -exec "${SERVER[*]}"
