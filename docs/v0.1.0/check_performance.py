"""Synthetic examples for one authorized cohort in docs/organization.md."""
from collections import Counter
from fractions import Fraction


def summarize(events, ledger):
    # Each tuple represents one immutable event with a per-task sequence.
    ordered = sorted(set(events))
    outcomes = {}
    for task, seq, result in ordered:
        if result in {"verified", "rework"}:
            outcomes.setdefault(task, []).append(result)
    latest = {task: result for task, seq, result in ordered}
    passed = sum(row[0] == "verified" for row in outcomes.values())
    counts = Counter(latest.values())
    charges = dict(ledger)  # one current settlement per charge ID
    cost = None
    if counts["verified"] and None not in charges.values():
        cost = Fraction(sum(charges.values()), counts["verified"])
    rate = Fraction(passed, len(outcomes)) if outcomes else None
    return rate, counts["needs_evidence"], cost


def check():
    events = [(task, 1, "verified") for task in "abc"]
    events += [("d", 1, "rework"), ("d", 2, "verified"),
               ("e", 1, "needs_evidence")]
    ledger = [("work", 90), ("fix", 20), ("review", 10)]
    expected = (Fraction(3, 4), 1, 30)
    assert summarize(events, ledger) == expected
    assert summarize(reversed(events * 2), ledger * 2) == expected
    assert summarize(events, ledger + [("pending", None)])[2] is None
    assert summarize(events[-1:], ledger) == (None, 1, None)
    assert summarize([("a", 1, "rework")], ledger) == (0, 0, None)
    assert summarize(events + [("e", 2, "verified")], ledger) == (Fraction(4, 5), 0, 24)
    print("Performance examples passed")


if __name__ == "__main__":
    check()
