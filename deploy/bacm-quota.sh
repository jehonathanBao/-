#!/usr/bin/env bash
# Read-only by default. Never accepts a raw block device or formats an existing file.
set -euo pipefail
umask 027

image_bytes=$((149000000000 / 4096 * 4096))
external_reserve=1000000000
host_free_floor=20000000000
mode=check
base=""
fail() { printf 'BACM quota check failed: %s\n' "$1" >&2; exit 1; }
usage() {
  cat <<'HELP'
Usage: bacm-quota.sh --base /existing-parent/bacm-quota [--check|--provision|--mount]

--check      Read-only validation (default); no files, mounts or services changed.
--provision  Root-only: create an entirely NEW dedicated directory and 149GB file,
             format only that newly-created file, and mount it. Requires 170GB
             host space (149GB image + 1GB external reserve + 20GB free floor).
--mount      Root-only: remount the previously provisioned, marked image after boot.

Never starts containers, edits fstab, changes existing databases, or formats disks.
Total physical budget: <=149GB backing file + <=1GB external reserve = 150GB decimal.
The deployment uses <=48MiB Docker logs and no unbounded external temporary volume.
HELP
}
while (($#)); do
  case "$1" in
    --base) (($#>=2)) || fail 'missing base'; base=$2; shift 2 ;;
    --check) mode=check; shift ;;
    --provision) mode=provision; shift ;;
    --mount) mode=mount; shift ;;
    -h|--help) usage; exit 0 ;;
    *) fail 'unknown argument' ;;
  esac
done
[[ $(uname -s) == Linux ]] || fail 'Linux required'
[[ "$base" =~ ^/[A-Za-z0-9/_-]+/bacm-quota$ ]] || fail 'absolute dedicated base ending /bacm-quota required'
[[ $(realpath -m -- "$base") == "$base" ]] || fail 'non-canonical path'
parent=$(dirname -- "$base")
[[ -d "$parent" && ! -L "$parent" ]] || fail 'existing real parent directory required'
walk=$base
while [[ "$walk" != / ]]; do
  [[ ! -L "$walk" ]] || fail 'symlink component forbidden'
  walk=$(dirname -- "$walk")
done
for executable in stat findmnt losetup mount df python3; do command -v "$executable" >/dev/null || fail 'required system utility missing'; done
allocation_helper=$(dirname -- "$(realpath -- "${BASH_SOURCE[0]}")")/bacm-allocation-check.py
[[ -f "$allocation_helper" && ! -L "$allocation_helper" ]] || fail 'allocation inspector missing'
case "$(findmnt -rn -o FSTYPE -T "$parent")" in ext4|xfs) ;; *) fail 'host backing filesystem must be ext4 or xfs';; esac
image=$base/bacm-149gb.ext4
target=$base/data
marker=$base/.bacm-quota-v1
host_free() { df -B1 --output=avail "$parent" | tail -n1 | tr -d ' '; }

if [[ "$mode" == provision ]]; then
  [[ $EUID == 0 ]] || fail 'provision requires root'
  [[ ! -e "$base" ]] || fail 'provision refuses any existing base'
  [[ $(host_free) -ge $((image_bytes+external_reserve+host_free_floor)) ]] || fail 'insufficient host space before allocation'
  command -v fallocate >/dev/null || fail 'fallocate is required; sparse fallback is prohibited'
  command -v mkfs.ext4 >/dev/null || fail 'mkfs.ext4 is required'
  mkdir -m 0755 -- "$base"
  printf 'bacm-quota-v1\nimage_bytes=%s\n' "$image_bytes" > "$marker"
  chmod 0644 -- "$marker"
  # Noclobber creation precedes fallocate; no existing file can be reused.
  ( set -o noclobber; : > "$image" ) || fail 'image already exists'
  fallocate -l "$image_bytes" -- "$image"
  [[ -f "$image" && ! -L "$image" && $(stat -c %s -- "$image") -eq $image_bytes && $(stat -c %h -- "$image") -eq 1 ]] || fail 'new image verification failed'
  mkfs.ext4 -q -F -m 0 -E nodiscard,lazy_itable_init=0,lazy_journal_init=0 -L BACM_ANOMALY -- "$image"
  # Zeroing during mkfs may punch holes independently of its discard setting.
  # Plain fallocate restores private reserved blocks without changing file data.
  fallocate -l "$image_bytes" -- "$image"
  chmod 0600 -- "$image"
  mkdir -m 0755 -- "$target"
  mount -o loop,nodev,nosuid,noexec,nodiscard -- "$image" "$target"
  install -d -m 0750 -o 10001 -g 10001 -- "$target/worker"
fi

[[ -f "$marker" && ! -L "$marker" ]] || fail 'ownership marker missing'
[[ $(cat -- "$marker") == "$(printf 'bacm-quota-v1\nimage_bytes=%s' "$image_bytes")" ]] || fail 'ownership marker mismatch'
[[ -f "$image" && ! -L "$image" && $(stat -c %h -- "$image") -eq 1 ]] || fail 'image must be an unlinked regular file'
[[ $(stat -c %s -- "$image") -eq $image_bytes ]] || fail 'image size mismatch'
[[ -d "$target" && ! -L "$target" ]] || fail 'mount directory missing or unsafe'
if [[ "$mode" == mount ]]; then
  [[ $EUID == 0 ]] || fail 'mount requires root'
  if ! findmnt -rn -M "$target" >/dev/null; then
    [[ -z $(find "$target" -mindepth 1 -maxdepth 1 -print -quit) ]] || fail 'refusing to hide files below unmounted mountpoint'
    mount -o loop,nodev,nosuid,noexec,nodiscard -- "$image" "$target"
  fi
fi
[[ $(findmnt -rn -o TARGET -M "$target") == "$target" ]] || fail 'dedicated filesystem is not mounted'
[[ $(findmnt -rn -o FSTYPE -M "$target") == ext4 ]] || fail 'unexpected filesystem type'
source=$(findmnt -rn -o SOURCE -M "$target")
[[ "$source" =~ ^/dev/loop[0-9]+$ ]] || fail 'mount source is not a loop device'
[[ $(losetup -n -O BACK-FILE -- "$source") == "$image" ]] || fail 'loop backing file mismatch'
# nodiscard alone does not stop FITRIM from host maintenance. Disable discard on
# this verified loop only; other filesystems and host-wide trim remain untouched.
discard_limit=/sys/class/block/${source##*/}/queue/discard_max_bytes
[[ -f "$discard_limit" ]] || fail 'loop discard boundary unavailable'
if [[ "$mode" == provision || "$mode" == mount ]]; then
  printf '0\n' > "$discard_limit"
fi
[[ $(cat -- "$discard_limit") == 0 ]] || fail 'loop discard boundary must be zero'
options=$(findmnt -rn -o OPTIONS -M "$target")
for required in nodev nosuid noexec; do [[ ",$options," == *",$required,"* ]] || fail 'mount safety option missing'; done
[[ ! "$options" =~ (^|,)discard(=|,|$) ]] || fail 'discard may release reserved backing blocks'
[[ -d "$target/worker" && ! -L "$target/worker" ]] || fail 'worker directory unsafe or missing'
[[ $(stat -c %u -- "$target/worker") -eq 10001 ]] || fail 'worker owner mismatch'
[[ $(host_free) -ge $host_free_floor ]] || fail 'host free floor breached'
# FIEMAP proves contiguous allocation, including unwritten preallocated extents.
# Host extent-tree metadata may add up to 16MiB; deduct it from the 1GB reserve.
allocation=$(python3 "$allocation_helper" "$image" "$image_bytes") || fail 'backing allocation inspection failed'
printf '{"quotaVerified":true,"imageBytes":%s,"externalReserveBytes":%s,"totalBudgetBytes":150000000000,"hostFreeBytes":%s,"allocation":%s}\n' "$image_bytes" "$external_reserve" "$(host_free)" "$allocation"
