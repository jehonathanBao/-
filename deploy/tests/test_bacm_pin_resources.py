import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "bacm_pin", Path(__file__).resolve().parents[1] / "bacm-pin-resources.py"
)
pin = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pin)


class ScopeChecks(unittest.TestCase):
    def setUp(self):
        self.cid = "a" * 64
        self.scope = "docker-" + self.cid + ".scope"
        self.path = "/system.slice/" + self.scope
        self.container = dict(id=self.cid, pid=123, running=True, project="bacm-anomaly", service="bacm-anomaly", memory=pin.MEMORY_LIMIT, swap=pin.MEMORY_LIMIT)
        self.properties = dict(Id=self.scope, ControlGroup=self.path, ActiveState="active")

    def test_matching_owned_scope_accepted(self):
        scope, _ = pin.identify_scope(self.container, "0::" + self.path, self.properties)
        self.assertEqual(scope, self.scope)

    def test_other_project_or_service_rejected(self):
        for field in ("project", "service"):
            with self.subTest(field=field), self.assertRaisesRegex(ValueError, "not_owned_worker"):
                pin.identify_scope({**self.container, field: "backend"}, "0::" + self.path, self.properties)

    def test_different_process_cgroup_rejected(self):
        with self.assertRaisesRegex(ValueError, "worker_cgroup_scope_mismatch"):
            pin.identify_scope(self.container, "0::/system.slice/docker-other.scope", self.properties)

    def test_different_systemd_scope_rejected(self):
        with self.assertRaisesRegex(ValueError, "systemd_scope_mismatch"):
            pin.identify_scope(self.container, "0::" + self.path, {**self.properties, "ControlGroup": "/system.slice/docker-other.scope"})

    def test_invalid_ids_and_stopped_workers_rejected(self):
        for patch in ({"id": "../other"}, {"pid": 0}, {"pid": True}, {"running": False}):
            with self.subTest(patch=patch), self.assertRaises(ValueError):
                pin.identify_scope({**self.container, **patch}, "0::" + self.path, self.properties)

    def test_unexpected_docker_limits_rejected(self):
        with self.assertRaisesRegex(ValueError, "docker_resource_configuration_mismatch"):
            pin.identify_scope({**self.container, "swap": -1}, "0::" + self.path, self.properties)


if __name__ == "__main__":
    unittest.main()
