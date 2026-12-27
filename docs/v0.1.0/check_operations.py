"""Illustrative operations rules with authenticated inputs and synthetic measures."""
from statistics import median


def route(kind, *, actor, approved=False, scoped=False, funded=False):
    if kind == "project":
        if actor != "owner":
            return "deny"
        return "create" if approved else "draft"
    if kind == "improvement":
        return "schedule" if scoped and funded else "record"
    return "observe"


def progress(measurements):
    values = dict(measurements)  # immutable measurement ID and minutes
    return (90 - median(values.values())) / 60 if values else None


def check():
    for actor in ("gm", "employee", "timer"):
        assert route("project", actor=actor, approved=True) == "deny"
        assert route("market_signal", actor=actor) == "observe"
    assert route("project", actor="owner") == "draft"
    assert route("project", actor="owner", approved=True) == "create"
    for scoped in (False, True):
        for funded in (False, True):
            result = route("improvement", actor="employee", scoped=scoped, funded=funded)
            assert result == ("schedule" if scoped and funded else "record")
    assert progress([]) is None
    assert progress([("a", 50), ("b", 70), ("a", 50)]) == 0.5
    print("Operations examples passed")


if __name__ == "__main__":
    check()
