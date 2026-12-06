#!/usr/bin/env python3
"""Pin only the owned worker's systemd scope limits after Compose starts it."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys

MEMORY_LIMIT = 1610612736
PROJECT = SERVICE = "bacm-anomaly"
DOCKER = "/usr/bin/docker"
SYSTEMCTL = "/usr/bin/systemctl"
INSPECT = (
    '{"id":{{json .Id}},"pid":{{.State.Pid}},"running":{{.State.Running}},'
    '"project":{{json (index .Config.Labels "com.docker.compose.project")}},'
    '"service":{{json (index .Config.Labels "com.docker.compose.service")}},'
    '"memory":{{.HostConfig.Memory}},"swap":{{.HostConfig.MemorySwap}}}'
)


def run(*args):
    result = subprocess.run(args, check=False, capture_output=True, text=True, timeout=45)
    if result.returncode:
        raise ValueError("resource_command_failed")
    return result.stdout.strip()


def identify_scope(container, cgroup_text, properties):
    cid = container.get("id", "")
    pid = container.get("pid")
    if not isinstance(cid, str) or not re.fullmatch(r"[a-f0-9]{64}", cid):
        raise ValueError("invalid_container_id")
    if container.get("project") != PROJECT or container.get("service") != SERVICE:
        raise ValueError("not_owned_worker")
    if container.get("running") is not True or type(pid) is not int or pid <= 1:
        raise ValueError("worker_not_running")
    if container.get("memory") != MEMORY_LIMIT or container.get("swap") != MEMORY_LIMIT:
        raise ValueError("docker_resource_configuration_mismatch")
    scope = "docker-" + cid + ".scope"
    expected = "/system.slice/" + scope
    paths = [line.removeprefix("0::") for line in cgroup_text.splitlines() if line.startswith("0::")]
    if paths != [expected]:
        raise ValueError("worker_cgroup_scope_mismatch")
    if properties.get("Id") != scope or properties.get("ControlGroup") != expected:
        raise ValueError("systemd_scope_mismatch")
    if properties.get("ActiveState") != "active":
        raise ValueError("scope_not_active")
    return scope, Path("/sys/fs/cgroup") / expected.lstrip("/")


def inspect(cid):
    return json.loads(run(DOCKER, "inspect", "--format", INSPECT, cid))


def show(scope):
    output = run(
        SYSTEMCTL, "show", scope,
        "--property=Id,ControlGroup,ActiveState,MemoryMax,MemorySwapMax",
    )
    return dict(line.split("=", 1) for line in output.splitlines() if "=" in line)


def pin():
    if sys.platform != "linux" or os.geteuid() != 0:
        raise ValueError("linux_root_required")
    ids = run(
        DOCKER, "ps", "--no-trunc", "--filter", "status=running",
        "--filter", "label=com.docker.compose.project=" + PROJECT,
        "--filter", "label=com.docker.compose.service=" + SERVICE,
        "--format", "{{.ID}}",
    ).splitlines()
    if len(ids) != 1 or not re.fullmatch(r"[a-f0-9]{64}", ids[0]):
        raise ValueError("exactly_one_owned_worker_required")
    cid = ids[0]
    container = inspect(cid)
    scope = "docker-" + cid + ".scope"
    pid = container.get("pid")
    if type(pid) is not int or pid <= 1:
        raise ValueError("worker_not_running")
    scope, path = identify_scope(container, Path(f"/proc/{pid}/cgroup").read_text(), show(scope))
    run(SYSTEMCTL, "set-property", "--runtime", scope,
        "MemoryMax=" + str(MEMORY_LIMIT), "MemorySwapMax=0")
    # Detect a stopped/replaced process rather than claiming success from an old scope.
    current = inspect(cid)
    if current.get("pid") != pid:
        raise ValueError("worker_changed_during_pin")
    properties = show(scope)
    identify_scope(current, Path(f"/proc/{pid}/cgroup").read_text(), properties)
    if properties.get("MemoryMax") != str(MEMORY_LIMIT) or properties.get("MemorySwapMax") != "0":
        raise ValueError("systemd_limits_not_verified")
    if (path / "memory.max").read_text().strip() != str(MEMORY_LIMIT) or (path / "memory.swap.max").read_text().strip() != "0":
        raise ValueError("kernel_limits_not_verified")
    print('{"scopeLimitsPinned":true,"memoryLimitBytes":1610612736,"swapBytes":0}')


if __name__ == "__main__":
    try:
        if len(sys.argv) != 1:
            raise ValueError("no_arguments_accepted")
        pin()
    except (OSError, ValueError, subprocess.TimeoutExpired):
        # No inspect payloads, subprocess output or credentials enter logs.
        print("BACM scope resource verification failed", file=sys.stderr)
        sys.exit(1)
