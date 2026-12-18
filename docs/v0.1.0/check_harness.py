"""Executable design examples. No credentials, network, database or real tools."""
from dataclasses import dataclass, replace
from itertools import product


@dataclass(frozen=True)
class Snapshot:
    terminal: bool = False
    stopped: bool = False
    granted: bool = True
    operation: str = "prepared"
    evidence: str = "none"
    remaining_steps: int = 1
    stalled: bool = False
    approval: str = "valid"
    action: str = "model"
    calls_left: int = 1
    available: int = 100
    estimate: int = 70


def decide(s):
    """One scheduling decision after deduplication and receipt accounting."""
    if s.terminal:
        return "ignore"
    if s.stopped or not s.granted:
        return "stop"
    if s.operation in {"dispatching", "unknown"}:
        return "reconcile"
    if s.operation == "observed":
        return {"pass": "record_success", "missing": "wait_evidence",
                "fail": "record_failure", "stale": "verify"}.get(s.evidence, "verify")
    if s.operation != "prepared":
        return "reject"
    if s.remaining_steps <= 0 or s.stalled:
        return "escalate"
    if s.approval != "valid":
        return "wait_approval" if s.approval == "required" else "reject"
    if s.action not in {"model", "tool", "local"}:
        return "reject"
    if s.action == "model" and s.calls_left <= 0:
        return "call_limit"
    if s.estimate is None or not 0 <= s.estimate <= s.available:
        return "budget_limit"
    return s.action


def check():
    base = Snapshot()
    cases = [
        ({}, "model"),
        ({"terminal": True}, "ignore"),
        ({"stopped": True, "operation": "unknown"}, "stop"),
        ({"operation": "dispatching"}, "reconcile"),
        ({"operation": "unknown"}, "reconcile"),
        ({"operation": "observed", "calls_left": 0, "remaining_steps": 0}, "verify"),
        ({"operation": "observed", "evidence": "stale"}, "verify"),
        ({"operation": "observed", "evidence": "missing"}, "wait_evidence"),
        ({"operation": "observed", "evidence": "pass"}, "record_success"),
        ({"stalled": True}, "escalate"),
        ({"remaining_steps": 0}, "escalate"),
        ({"approval": "required", "action": "tool"}, "wait_approval"),
        ({"approval": "expired", "action": "tool"}, "reject"),
        ({"calls_left": 0}, "call_limit"),
        ({"available": 69}, "budget_limit"),
        ({"estimate": None}, "budget_limit"),
        ({"action": "tool", "estimate": 0, "calls_left": 0}, "tool"),
        ({"action": "shell_text"}, "reject"),
    ]
    for fields, expected in cases:
        state = replace(base, **fields)
        assert decide(state) == expected, state

    # Across this grid a model or tool can dispatch only in the fully eligible case.
    for action in ("tool", "model"):
        for flags in product((False, True), repeat=6):
            stopped, revoked, uncertain, expired, exhausted, duplicate = flags
            state = replace(base, action=action, stopped=stopped, granted=not revoked,
                            operation="unknown" if uncertain else "prepared",
                            approval="expired" if expired else "valid",
                            available=0 if exhausted else 100, terminal=duplicate)
            assert (decide(state) == action) == (not any(flags)), state

    # Synthetic exact annual-to-monthly comparison, preserving billing terms.
    local = replace(base, action="local", calls_left=0, available=0, estimate=0)
    assert decide(local) == "local"
    rows = [(1200, "year", "TWD"), (110, "month", "TWD"), (99, "month", None)]
    accepted = [(price // 12 if unit == "year" else price, unit)
                for price, unit, currency in rows if currency == "TWD"]
    assert accepted == [(100, "year"), (110, "month")]
    assert accepted[1][0] - accepted[0][0] == 10 and len(rows) - len(accepted) == 1
    print(f"Harness design OK ({len(cases)} examples, 128 dispatch combinations, price fixture)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    check()
