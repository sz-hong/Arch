"""Context design examples with synthetic token counts, never calling a model."""
import argparse
from dataclasses import dataclass, replace
from itertools import islice


@dataclass(frozen=True)
class Scope:
    project: str
    session: str
    allowed: frozenset  # current authorized source versions, including branch restrictions


@dataclass(frozen=True)
class Block:
    ref: str
    tokens: int
    size: int
    project: str = "A"
    session: str = "chat"
    sources: tuple = ()  # flattened dependency closure of derived content


def permitted(block, scope):
    return (block.project == scope.project and block.session == scope.session
            and block.ref in scope.allowed and set(block.sources) <= scope.allowed)


def pack(scope, mandatory, recent, *, window=8192, output=1024, margin=256,
         overhead=128, byte_limit=256 * 1024, max_candidates=32):
    """Sizes include encoded delimiters; byte_limit excludes fixed envelope bytes."""
    space = window - output - margin - overhead
    if any(not permitted(b, scope) for b in mandatory):
        raise PermissionError("required source unavailable")
    space -= sum(b.tokens for b in mandatory)
    byte_limit -= sum(b.size for b in mandatory)
    if min(space, byte_limit) < 0:
        raise ValueError("context_limit")
    chosen = []
    for turn in islice(recent, max_candidates):
        if not permitted(turn, scope):
            continue
        if turn.tokens > space or turn.size > byte_limit:
            break
        chosen.append(turn)
        space -= turn.tokens
        byte_limit -= turn.size
    return list(reversed(chosen)), space


def select_optional(scope, ranked, quotas):
    """Pre-ranked independent fragments, after reserving mandatory tokens."""
    left = dict(quotas)
    selected, deferred = [], []
    for category, block in ranked:
        if not permitted(block, scope):
            continue
        if block.tokens <= left[category]:
            selected.append(block)
            left[category] -= block.tokens
        else:
            deferred.append(block)
    spare = sum(left.values())
    for block in deferred:
        if block.tokens <= spare:
            selected.append(block)
            spare -= block.tokens
    return selected, spare


def should_summarize(cost, savings_per_call, future_calls, available):
    return (cost is not None and 0 <= cost <= available
            and savings_per_call > 0 and future_calls > 0
            and cost < savings_per_call * future_calls)


def paths(start, scope, adjacency, hops=2, fanout=8, limit=32):
    """Synthetic authorized evidence paths. Charge the starting node to the cap."""
    if start not in scope.allowed or limit < 1:
        return {}
    seen = {start: ()}
    frontier = [start]
    for _ in range(hops):
        following = []
        for node in frontier:
            eligible = ((edge, end) for edge, end in adjacency.get(node, ())
                        if edge in scope.allowed and end in scope.allowed)
            for edge, end in islice(eligible, fanout):
                if len(seen) >= limit:
                    return seen
                if end not in seen:
                    seen[end] = seen[node] + ((edge, end),)
                    following.append(end)
        frontier = following
    return seen


def seed_routes(local_ready, vector_ready, model_key, index_key):
    """Graph entry points. Keys include model revision and preprocessing."""
    routes = {"id", "keyword"}
    if local_ready and vector_ready and model_key and model_key == index_key:
        routes.add("local_vector")
    return routes


def check_graph():
    graph = {"test": [("verified", "decision")],
             "decision": [("loop", "test"), ("used", "release")],
             "release": [("next", "other")]}
    scope = Scope("A", "chat", frozenset({"test", "verified", "decision", "loop",
                                           "used", "release", "next", "other"}))
    key = ("v1", "norm1", 384)
    assert seed_routes(True, True, key, key) == {"id", "keyword", "local_vector"}
    for local, vector, index in [(False, True, key), (True, False, key),
                                 (True, True, ("v2", "norm1", 384)),
                                 (True, True, ("v1", "norm2", 384))]:
        assert seed_routes(local, vector, key, index) == {"id", "keyword"}
    result = paths("test", scope, graph)
    assert result["release"] == (("verified", "decision"), ("used", "release"))
    assert len(result) == 3 and "other" not in result
    assert len(paths("test", scope, graph, limit=2)) == 2
    assert "release" not in paths("test", scope, graph, fanout=1)
    for ref in ("test", "verified", "decision", "used", "release"):
        revoked = replace(scope, allowed=scope.allowed - {ref})
        assert "release" not in paths("test", revoked, graph)
    print("Graph examples OK (local-only fallback, two hops, cycle, caps, node and edge revocation)")


def check():
    scope = Scope("A", "chat", frozenset({"goal", "log@1", "note", "summary"}))
    goal = Block("goal", 1784, 1000)
    log = Block("log@1", 4500, 9000)
    note = Block("note", 500, 1000)
    summary = Block("summary", 200, 400, sources=("log@1",))
    assert pack(scope, [goal], [note, log]) == ([log, note], 0)
    assert pack(scope, [goal], [note, replace(log, tokens=4501)]) == ([note], 4500)
    assert pack(scope, [goal], [note], window=3500)[0] == []
    assert pack(scope, [goal], [note], byte_limit=1999)[0] == []
    assert pack(scope, [goal], [replace(note, project="B"), replace(log, session="private")])[0] == []
    assert pack(scope, [goal], [summary])[0] == [summary]
    revoked = replace(scope, allowed=scope.allowed - {"log@1"})
    assert pack(revoked, [goal], [summary, log, note])[0] == [note]
    for current, required, error in [(scope, replace(goal, tokens=6785), ValueError),
                                     (revoked, summary, PermissionError)]:
        try:
            pack(current, [required], [])
        except error:
            pass
        else:
            raise AssertionError("unsafe required input")
    quotas = {"tests": 3000, "code": 2000}
    tests = replace(note, tokens=800)
    code = replace(log, tokens=4200)
    ranked = [("tests", tests), ("code", code)]
    assert select_optional(scope, ranked, quotas) == ([tests, code], 0)
    overflow = [("code", replace(log, tokens=4201)), ("code", summary)]
    assert select_optional(scope, ranked[:1] + overflow, quotas) == ([tests, summary], 4000)
    assert select_optional(revoked, ranked + [("code", summary)], quotas) == ([tests], 4200)
    # Revalidate a previously assembled prefix before either cache can reuse it.
    prefix = [goal, summary]
    assert all(permitted(b, scope) for b in prefix)
    assert not all(permitted(b, revoked) for b in prefix)
    assert not should_summarize(30, 10, 3, 100)
    assert not should_summarize(30, 10, 4, 29)
    assert should_summarize(30, 10, 4, 30)
    print("Context examples OK (capacity, bytes, scope, revocation, summary cost)")


def check_history(db):
    # Test-only metadata. No prompt bodies or production schema changes.
    db.execute("""CREATE TEMP TABLE history_sample AS
        SELECT i AS id, i % 2 AS project_id, i % 5 AS session_id,
               i % 7 <> 0 AS completed FROM generate_series(1, 1000000) AS i""")
    db.execute("""CREATE INDEX sample_recent ON history_sample
                  (project_id, session_id, id DESC) WHERE completed""")
    db.execute("ANALYZE history_sample")
    query = """SELECT id FROM history_sample WHERE completed
               AND project_id=0 AND session_id=0 AND id < %s
               ORDER BY id DESC LIMIT 32"""
    with db.transaction():
        pages = []
        cursor = 1000001
        for _ in range(2):
            ids = [row[0] for row in db.execute(query, (cursor,))]
            assert len(ids) == 32
            pages.extend(ids)
            cursor = ids[-1]
        expected = (i for i in range(1000000, 0, -10) if i % 7)
        assert pages == list(islice(expected, 64))
        plan = db.execute("EXPLAIN (ANALYZE, FORMAT JSON) " + query, (1000001,)).fetchone()[0]
    print("PostgreSQL history OK (1M rows, 2 x 32 references, first page:",
          plan[0]["Plan"]["Plans"][0]["Node Type"] + ")")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    parser = argparse.ArgumentParser()
    parser.add_argument("--postgres", action="store_true")
    args = parser.parse_args()
    check()
    check_graph()
    if args.postgres:
        from check import temporary_cluster
        with temporary_cluster() as (connect, _, _), connect() as db:
            check_history(db)
