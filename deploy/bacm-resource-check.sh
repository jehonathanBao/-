#!/usr/bin/env bash
# Read-only post-start acceptance; prints selected non-secret settings only.
set -euo pipefail
[[ $# == 1 ]] || { printf 'Usage: bacm-resource-check.sh CONTAINER_ID_OR_NAME\n' >&2; exit 1; }
container=$1
[[ "$container" =~ ^[A-Za-z0-9_.-]+$ ]] || { printf 'Invalid container identifier\n' >&2; exit 1; }
read -r memory swap readonly maxsize maxfiles < <(docker inspect --format '{{.HostConfig.Memory}} {{.HostConfig.MemorySwap}} {{.HostConfig.ReadonlyRootfs}} {{index .HostConfig.LogConfig.Config "max-size"}} {{index .HostConfig.LogConfig.Config "max-file"}}' "$container")
[[ "$memory" == 1610612736 && "$swap" == 1610612736 && "$readonly" == true && "$maxsize" == 16m && "$maxfiles" == 3 ]] || { printf 'Memory, swap, read-only root, or log cap differs from required configuration\n' >&2; exit 1; }
# Docker inspect proves daemon settings; cgroup files prove the running boundary.
docker exec "$container" /bin/sh -c 'test "$(cat /sys/fs/cgroup/memory.max)" = 1610612736 && test "$(cat /sys/fs/cgroup/memory.swap.max)" = 0' || { printf 'Running cgroup v2 memory/swap boundary not verified\n' >&2; exit 1; }
printf '{"resourceLimitsVerified":true,"memoryLimitBytes":1610612736,"swapBytes":0,"maxLogBytes":50331648,"rootReadOnly":true}\n'
