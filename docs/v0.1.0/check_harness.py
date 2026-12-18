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
        return "wait_approval" if s.action != "tool" and s.approval == "required" else "reject"
    if s.action not in {"model", "tool", "local"}:
        return "reject"
    if s.action == "model" and s.calls_left <= 0:
        return "call_limit"
    if s.estimate is None or not 0 <= s.estimate <= s.available:
        return "budget_limit"
    return s.action


def route(*, event=False, complex_task=False, plan=False, template=False,
          ready=True, workflow=False, needs_reasoning=False):
    """Select a proposal after control checks. Never dispatch or spend here."""
    if not event or not ready:
        return "wait"
    if complex_task and not plan:
        return "load_template" if template else "request_plan"
    if workflow:
        return "workflow"
    if needs_reasoning:
        return "request_reasoning"
    return "report_gap"


def check_routes():
    # No work on idle ticks, even when an exception needs interpretation.
    assert route(needs_reasoning=True) == "wait"
    assert route(event=True, workflow=True, needs_reasoning=True) == "workflow"
    assert route(event=True) == "report_gap"
    task = dict(event=True, complex_task=True)
    assert route(**task, template=True) == "load_template"
    assert route(**task, workflow=True) == "request_plan"
    task["plan"] = True
    assert route(**task, ready=False, workflow=True) == "wait"
    assert route(**task, ready=False, needs_reasoning=True) == "wait"

    # An exception consumes the last call. The next event resumes local work.
    budget = Snapshot(calls_left=1)
    trace = []
    for workflow in (True, False, True):
        proposal = route(**task, workflow=workflow, needs_reasoning=not workflow)
        assert proposal in {"request_reasoning", "workflow"}
        action = "model" if proposal == "request_reasoning" else "local"
        result = decide(replace(budget, action=action, estimate=70 if action == "model" else 0))
        trace.append(result)
        if result == "model":
            budget = replace(budget, calls_left=budget.calls_left - 1,
                             available=budget.available - 70)
    assert trace == ["local", "model", "local"]
    assert decide(budget) == "call_limit"
    print("Hybrid loop routing OK (idle, workflow, plan, bounded reasoning, resume)")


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
        ({"approval": "required", "action": "tool"}, "reject"),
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
    check_routes()
    check()
