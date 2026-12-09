"""`vc sdk serve` as a child process: which binary, how it starts, and how a broken one is replaced."""

from __future__ import annotations

import json
import os
import signal
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import pytest
from conftest import alive, ok_file, wait_for

from vibranium import (
    ConnectionLost,
    EngineError,
    RpcError,
    SidecarError,
    VersionMismatchError,
    project,
)
from vibranium._binary import bundled_binary, vc_binary
from vibranium._sidecar import sidecar_args

OK = "services/users/ok.py"


def pid_of(path: Path) -> int:
    wait_for(path.exists)
    return int(path.read_text())


class TestBinary:
    def test_needs_vibranium_bin_and_never_looks_on_path(self, tmp_path: Path):
        on_path = tmp_path / "path"
        on_path.mkdir()
        (on_path / "vc").write_text("#!/bin/sh\n")
        (on_path / "vc").chmod(0o755)
        empty = tmp_path / "empty"
        with pytest.raises(SidecarError, match="VIBRANIUM_BIN is not set"):
            vc_binary({"PATH": str(on_path)}, empty)
        with pytest.raises(SidecarError, match="never looks on PATH"):
            vc_binary({"VIBRANIUM_BIN": ""}, empty)
        with project(tmp_path, env={"PATH": str(on_path)}) as p, pytest.raises(SidecarError):
            p.list_runs()

    def test_takes_vibranium_bin_first_then_the_bundled_binary(self, tmp_path: Path):
        bundled = tmp_path / "_bin"
        bundled.mkdir()
        (bundled / "vc").write_text("")
        assert vc_binary({"VIBRANIUM_BIN": "/opt/vc"}, bundled) == "/opt/vc"
        assert vc_binary({}, bundled) == str(bundled / "vc")
        assert bundled_binary(bundled, "win32") == bundled / "vc.exe"
        with pytest.raises(SidecarError):
            vc_binary({}, bundled, "win32")


class TestSidecar:
    def test_starts_sdk_serve_in_the_project_root_with_the_profile_and_sets(self, fake):
        p = fake("", profile=["ci", "eu"], sets={"userId": "u1", "limit": 3, "on": True})
        p.list_runs()
        assert json.loads(p.vc_version or "") == {
            "argv": [
                "sdk",
                "serve",
                "--profile",
                "ci,eu",
                "--set",
                "userId=u1",
                "--set",
                "limit=3",
                "--set",
                "on=true",
            ],
            "cwd": p.root,
        }
        assert sidecar_args() == ["sdk", "serve"]

    def test_refuses_a_vc_of_another_contract_major(self, fake):
        with pytest.raises(
            VersionMismatchError, match=r"vc speaks engine contract 2\.0\.0, this SDK"
        ):
            fake("major").list_runs()

    def test_maps_a_refused_initialize_to_a_version_mismatch_and_stops_the_sidecar(
        self, fake, tmp_path: Path
    ):
        pid_file = tmp_path / "pid"
        p = fake("refuse", env={"FAKE_VC_PID_FILE": str(pid_file)})
        with pytest.raises(
            VersionMismatchError, match=r"contract 2\.0\.0, this SDK speaks 1\.0\.0"
        ):
            p.list_runs()
        assert not alive(pid_of(pid_file))

    def test_keeps_any_other_refused_initialize_an_rpc_error_and_stops_the_sidecar(
        self, fake, tmp_path: Path
    ):
        pid_file = tmp_path / "pid"
        p = fake("badinit", env={"FAKE_VC_PID_FILE": str(pid_file)})
        with pytest.raises(RpcError) as raised:
            p.list_runs()
        assert not isinstance(raised.value, VersionMismatchError)
        assert (raised.value.code, raised.value.message) == (
            -32602,
            "initialize needs a contractVersion",
        )
        assert not alive(pid_of(pid_file))

    def test_fails_every_request_when_the_sidecar_sends_an_error_with_a_null_id(self, fake):
        p = fake("nullid")
        with pytest.raises(
            ConnectionLost,
            match=r"the sidecar refused a message: the message is not JSON \(-32700\)",
        ):
            p.list_runs()
        with pytest.raises(ConnectionLost):
            p.get_run()

    def test_drops_a_broken_sidecar_stops_it_and_starts_a_new_one(self, fake_env, tmp_path: Path):
        pid_file = tmp_path / "pid"
        env = fake_env("nullid", FAKE_VC_PID_FILE=str(pid_file))
        with project(tmp_path, env=env) as p:
            with pytest.raises(ConnectionLost):
                p.list_runs()
            first = pid_of(pid_file)
            env["FAKE_VC_MODE"] = ""
            assert p.run().result(10).ok
            second = pid_of(pid_file)
            assert second != first
            wait_for(lambda: not alive(first))
            assert alive(second)

    def test_compiles_a_queued_operation_on_the_sidecar_that_replaced_a_broken_one(
        self, fake, tmp_path: Path
    ):
        pid_file = tmp_path / "pid"
        p = fake("", env={"FAKE_VC_RUN_DELAY_MS": "300", "FAKE_VC_PID_FILE": str(pid_file)})
        p.add(ok_file(), OK)
        holding = [p.run() for _ in range(64)]
        queued = p.run()
        first = pid_of(pid_file)
        time.sleep(0.1)
        os.kill(first, signal.SIGKILL)
        for handle in holding:
            with pytest.raises(ConnectionLost):
                handle.result(10)
        assert queued.result(10).ok
        assert pid_of(pid_file) != first

    def test_drops_the_sidecar_when_a_release_fails(self, fake, tmp_path: Path):
        pid_file = tmp_path / "pid"
        p = fake("norelease", env={"FAKE_VC_PID_FILE": str(pid_file)})
        p.add(ok_file(), OK)
        assert p.run().result(10).ok
        first = pid_of(pid_file)
        wait_for(lambda: not alive(first))
        assert p.check() == []
        assert pid_of(pid_file) != first

    def test_keeps_at_most_64_requests_in_flight(self, fake):
        p = fake("", env={"FAKE_VC_RUN_DELAY_MS": "600"})
        runs = [p.run() for _ in range(70)]
        with ThreadPoolExecutor(20) as pool:
            others = [pool.submit(p.list_runs) for _ in range(10)]
            others += [pool.submit(p.call, "users#get") for _ in range(10)]
            assert all(run.result(20).ok for run in runs)
            for other in others:
                other.result(20)

    def test_retries_a_busy_answer_a_few_times_with_backoff(self, fake):
        fake("", env={"FAKE_VC_BUSY": "3"}).list_runs()
        with pytest.raises(RpcError) as raised:
            fake("", env={"FAKE_VC_BUSY": "100"}).list_runs()
        assert raised.value.code == -32001
        assert raised.value.message.endswith("(refusal 5)")

    def test_fails_only_the_run_with_a_malformed_event(self, fake, tmp_path: Path):
        pid_file = tmp_path / "pid"
        p = fake("", env={"FAKE_VC_RUN_DELAY_MS": "20", "FAKE_VC_PID_FILE": str(pid_file)})
        p.add(ok_file(), OK)
        bad, good = p.run(select="malformed"), p.run()
        with pytest.raises(ConnectionLost, match="malformed"):
            bad.result(10)
        assert good.result(10).ok
        pid = pid_of(pid_file)
        assert list(p.list_runs().runs) == []
        assert pid_of(pid_file) == pid

    def test_reports_how_the_sidecar_died_with_its_stderr(self, fake, tmp_path: Path):
        with pytest.raises(SidecarError, match="sdk serve exited with code 3:\nboom: no project"):
            fake("exit").list_runs()
        with (
            project(tmp_path, env={"VIBRANIUM_BIN": "/nonexistent/vc"}) as missing,
            pytest.raises(SidecarError, match=r"could not start /nonexistent/vc: .*No such file"),
        ):
            missing.list_runs()

    def test_starts_again_after_a_failed_start(self, fake_env, tmp_path: Path):
        env = fake_env("exit")
        with project(tmp_path, env=env) as p:
            with pytest.raises(SidecarError):
                p.list_runs()
            env["FAKE_VC_MODE"] = ""
            assert list(p.list_runs().runs) == []

    def test_fails_cleanly_on_a_sidecar_that_breaks_the_framing(self, fake):
        p = fake("garbage")
        with pytest.raises(
            SidecarError, match="sdk serve broke the protocol: the sidecar broke the framing"
        ):
            p.list_runs()
        p.close()

    def test_reads_messages_written_a_byte_at_a_time(self, fake):
        assert list(fake("trickle").list_runs().runs) == []

    def test_surfaces_engine_errors_with_their_connect_code(self, fake):
        with pytest.raises(EngineError) as raised:
            fake().get_run(404)
        assert (raised.value.connect_code, raised.value.message) == ("not_found", "no run 404")

    def test_ends_the_sidecar_on_close_and_starts_another_on_next_use(self, fake, tmp_path: Path):
        pid_file = tmp_path / "pid"
        p = fake("", env={"FAKE_VC_PID_FILE": str(pid_file)})
        p.list_runs()
        first = pid_of(pid_file)
        p.close()
        assert not alive(first)
        p.list_runs()
        assert pid_of(pid_file) != first
