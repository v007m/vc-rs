"""Runs of one vc test file: the instances pytest will run start together, and each item waits
for its own result (D338)."""

from __future__ import annotations

import threading
from collections import defaultdict
from collections.abc import Sequence
from concurrent.futures import Future
from concurrent.futures import TimeoutError as FutureTimeout

from pytest_vibranium._session import Instance, Key, VcSession, key_of
from vibranium.engine.v1 import events_pb2 as events_pb
from vibranium.results.v1 import results_pb2 as results_pb

Outcome = results_pb.Test | str
"""The instance's result, or why there is none."""


def selectors(owner: str, instances: Sequence[Instance], chosen: Sequence[Instance]) -> list[str]:
    """The selection for `chosen`: the whole file, whole tests, or single instances (`test:n`)."""
    if len(chosen) == len(instances):
        return [owner]
    picked = {item.key for item in chosen}
    tests = list(dict.fromkeys(item.test for item in instances))
    out: list[str] = []
    for test in tests:
        every = [item for item in instances if item.test == test]
        some = [item for item in every if item.key in picked]
        if len(some) == len(every):
            out.append(test)
        else:
            out += [f"{item.test}:{item.ordinal}" for item in some]
    return out


class _Seen:
    """The checks and exchanges a run's events gave each test instance, which its finished test
    does not repeat. vc redacts exchanges before it sends them (D338)."""

    def __init__(self) -> None:
        self._checks: dict[int, list[results_pb.Check]] = defaultdict(list)
        self._exchanges: dict[int, list[results_pb.Exchange]] = defaultdict(list)

    def note(self, data: object) -> None:
        if isinstance(data, events_pb.CheckEvaluated) and data.owner.HasField("instance"):
            self._checks[data.owner.instance].append(data.check)
        elif isinstance(data, events_pb.Exchanged) and data.owner.HasField("instance"):
            self._exchanges[data.owner.instance].append(data.exchange)

    def test(self, finished: events_pb.TestFinished) -> results_pb.Test:
        test = results_pb.Test()
        test.CopyFrom(finished.test)
        if finished.HasField("instance"):
            if not test.checks:
                test.checks.extend(self._checks.pop(finished.instance, []))
            if not test.exchanges:
                test.exchanges.extend(self._exchanges.pop(finished.instance, []))
        return test


class FileRun:
    """One vc test file's runs. A result is used once, so a rerun plugin runs its item again alone."""

    def __init__(self, session: VcSession, owner: str, instances: Sequence[Instance]) -> None:
        self._session = session
        self._owner = owner
        self._instances = list(instances)
        self._slots: dict[Key, Future[Outcome]] = {}
        self._lock = threading.Lock()
        self._started = False

    def start(self, chosen: Sequence[Instance]) -> None:
        """Starts one run of the instances pytest will run, the first time it is called."""
        with self._lock:
            if self._started:
                return
            self._started = True
            if chosen:
                self._slots.update(
                    self._run(selectors(self._owner, self._instances, chosen), chosen)
                )

    def settle(self, item: Instance) -> Outcome:
        """Waits for `item`'s result, starting a run of it alone when no run holds it."""
        with self._lock:
            slot = self._slots.pop(item.key, None)
        if slot is None:
            slot = self._run([f"{item.test}:{item.ordinal}"], [item])[item.key]
        timeout = self._session.options.timeout
        try:
            return slot.result(timeout)
        except FutureTimeout:
            return f"vc gave no result for {item.test} within {timeout:g}s"

    def _run(self, select: list[str], chosen: Sequence[Instance]) -> dict[Key, Future[Outcome]]:
        slots: dict[Key, Future[Outcome]] = {item.key: Future() for item in chosen}
        thread = threading.Thread(
            target=self._stream,
            args=(select, dict(slots)),
            name=f"vibranium-pytest-{self._owner}",
            daemon=True,
        )
        thread.start()
        return slots

    def _stream(self, select: list[str], waiting: dict[Key, Future[Outcome]]) -> None:
        try:
            handle = self._session.project().run(select=select, record=False)
            seen = _Seen()
            for event in handle.events():
                data = event.data
                seen.note(data)
                if isinstance(data, events_pb.TestFinished) and data.HasField("test"):
                    slot = waiting.pop(key_of(data.test), None)
                    if slot is not None:
                        slot.set_result(seen.test(data))
            why = f"vc ended the run ({handle.result().status}) before this test finished"
        except Exception as error:
            why = str(error) or type(error).__name__
        for slot in waiting.values():
            slot.set_result(why)
