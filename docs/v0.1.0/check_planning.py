"""Synthetic planning examples for docs/organization.md. Python 3.9+, no external I/O."""
from graphlib import CycleError, TopologicalSorter


def order(graph):
    if any(parent not in graph for parents in graph.values() for parent in parents):
        raise ValueError("missing prerequisite")
    return list(TopologicalSorter(graph).static_order())


def ready(graph, verified, busy):
    return {n for n in order(graph)
            if n not in verified | busy and graph[n] <= verified}


def affected(old, new, changed):
    """Include downstream consumers on both sides of a revision."""
    order(old)
    order(new)
    dirty = set(changed)
    children = {}
    for graph in (old, new):
        for node, parents in graph.items():
            if old.get(node) != new.get(node):
                dirty.add(node)
            for parent in parents:
                children.setdefault(parent, set()).add(node)
    pending = list(dirty)
    while pending:
        for child in children.get(pending.pop(), ()):
            if child not in dirty:
                dirty.add(child)
                pending.append(child)
    return dirty.intersection(new)


def estimate(graph, verified, durations, costs):
    """Each remaining leaf task is counted once, assuming unlimited workers."""
    finish = {}
    total = 0
    for node in order(graph):
        if node in verified:
            finish[node] = 0
            continue
        total += costs[node]
        finish[node] = durations[node] + max((finish[p] for p in graph[node]), default=0)
    return total, max(finish.values(), default=0)


def reuse(required, templates, visible):
    # Each set describes already compatible, independently validated fragments.
    eligible = [key for key in visible if key in templates and required & templates[key]]
    if not eligible:
        return None, required
    selected = min(eligible, key=lambda key: (-len(required & templates[key]), key))
    return selected, required - templates[selected]


def owns_changes(role, assigned_scope, changes):
    """Synthetic ownership check using Core-resolved scopes, before policy checks."""
    allowed = {
        "owner": {"company_budget", "product_requirements"},
        "gm": {"milestone", "cross_department_dependency"},
        "manager": {"assignment", "department_order"},
        "employee": {"method", "tool_choice"},
    }
    return bool(changes and assigned_scope) and all(
        scope == assigned_scope and field in allowed.get(role, set())
        for scope, field in changes
    )


def check():
    assert owns_changes("employee", "E", [("E", "tool_choice")])
    assert not owns_changes("employee", "E", [("M", "method")])
    assert not owns_changes("employee", "E", [("E", "assignment")])
    assert owns_changes("manager", "eng", [("eng", "department_order")])
    assert not owns_changes("manager", "eng", [("market", "assignment")])
    edge = ("demo", "cross_department_dependency")
    assert not owns_changes("employee", "E", [("E", "method"), edge])
    assert not owns_changes("manager", "eng", [edge])
    assert owns_changes("gm", "demo", [edge])
    assert not owns_changes("gm", "demo", [("demo", "company_budget")])
    assert owns_changes("owner", "company", [("company", "company_budget")])

    graph = dict(M=set(), R=set(), P={"M", "R"}, E={"R"}, Q={"P", "E"}, G={"Q"})
    assert ready(graph, set(), set()) == {"M", "R"}
    assert ready(graph, {"R"}, {"M"}) == {"E"}
    assert ready(graph, {"R", "E", "M"}, set()) == {"P"}
    assert ready(graph, {"M", "R", "P", "E"}, {"Q"}) == set()
    for invalid, error in [(dict(graph, M={"G"}), CycleError),
                           (dict(graph, E={"absent"}), ValueError)]:
        try:
            order(invalid)
        except error as exc:
            assert type(exc) is error
        else:
            raise AssertionError("invalid graph accepted")

    dirty = affected(graph, graph, {"M"})
    assert dirty == {"M", "P", "Q", "G"}
    valid = set(graph) - dirty
    assert ready(graph, valid, set()) == {"M"}
    assert affected(graph, dict(graph, E={"P", "R"}), set()) == {"E", "Q", "G"}
    smaller = dict(graph, P={"R"})
    del smaller["M"]
    assert affected(graph, smaller, set()) == {"P", "Q", "G"}

    durations = dict(M=3, R=2, P=2, E=4, Q=1, G=1)
    costs = dict(M=10, R=20, P=20, E=30, Q=10, G=10)
    assert estimate(graph, set(), durations, costs) == (100, 8)
    cost, duration = estimate(graph, valid, durations, costs)
    assert (cost, duration) == (50, 7)
    remaining = min(160 - 100 - 10, 200 - 100 - 15)
    assert cost <= remaining and cost > remaining - 1

    templates = {"private": set(graph), "market": {"M"}, "full": set(graph)}
    assert reuse(set(graph), templates, {"market", "full"}) == ("full", set())
    assert reuse(set(graph), templates, {"market"}) == ("market", set(graph) - {"M"})
    assert reuse(set(graph), templates, set()) == (None, set(graph))
    print("Planning examples OK (ownership, DAG, revisions, budget, critical path, template scope)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    check()
