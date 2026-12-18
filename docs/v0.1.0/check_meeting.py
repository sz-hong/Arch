"""Synthetic single-round examples using Core-validated inputs."""
from itertools import permutations


def propose(*, allowed=True, duplicate=False, joint=True, funded=True):
    if not allowed:
        return "blocked"
    if duplicate:
        return "existing"
    if not joint:
        return "async"
    return "collect" if funded else "pending"


def integrate(entries, required, *, failed=False, major=False):
    # Entries are authorized, on-time submissions from one sealed round.
    views = {}
    for member, view in entries:
        if views.setdefault(member, view) != view:
            return "check_conflict"
    if required - views.keys():
        return "incomplete"
    if failed:
        return "rework"
    if major:
        return "owner"
    return "manager" if len(set(views.values())) > 1 else "recommend"


def check():
    assert propose(allowed=False, duplicate=True) == "blocked"
    assert propose(duplicate=True) == "existing"
    assert propose(joint=False) == "async"
    assert propose(funded=False) == "pending"
    assert propose() == "collect"
    entries = [("engineering", "ship"), ("marketing", "ship"), ("qa", "delay")]
    required = {"engineering", "qa"}
    for order in permutations(entries):
        assert integrate(order, required, failed=True) == "rework"
        assert integrate(order, required) == "manager"
        assert integrate(order, required, major=True) == "owner"
    assert integrate(entries[:2] * 2, required) == "incomplete"
    assert integrate(entries + [("qa", "ship")], required) == "check_conflict"
    assert integrate(entries[:2] * 2, {"engineering"}) == "recommend"
    print("Meeting proposal, evidence and decision examples passed")


if __name__ == "__main__":
    check()
