"""Sequential synthetic examples for the resource policy in docs/runtime.md."""


def dispatch(queue, slots, cpu, ram, requests, tokens):
    selected = []
    for priority, seq, provider, memory, demand in sorted(queue, key=lambda j: (-j[0], j[1])):
        if len(selected) >= min(slots, cpu):
            break
        if memory > ram or requests[provider] < 1 or demand > tokens[provider]:
            continue
        selected.append(seq)
        ram -= memory
        requests[provider] -= 1
        tokens[provider] -= demand
    return selected


def check():
    queue = [(1, 1, "b", 2, 10), (2, 3, "a", 2, 10), (2, 2, "a", 2, 10)]

    def choose(slots=3, cpu=3, ram=6, rpm=2, tpm=20):
        return dispatch(queue, slots, cpu, ram, {"a": rpm, "b": 1}, {"a": tpm, "b": 10})

    assert choose() == [2, 3, 1]
    assert choose(slots=1) == choose(cpu=1) == choose(ram=2) == [2]
    assert choose(rpm=0) == [1]
    assert choose(tpm=10) == [2, 1]

    available = dict(company=100, engineering=30, project=20, root=5)
    holds, paid = {}, {}

    def reserve(key, amount):
        if key in holds or key in paid or min(available.values()) < amount:
            return False
        holds[key] = amount
        for scope in available:
            available[scope] -= amount
        return True

    def settle(key, actual):
        if key in paid:
            return
        refund = holds.pop(key) - actual
        paid[key] = actual
        for scope in available:
            available[scope] += refund

    assert not reserve("over", 6)
    assert reserve("call", 4)
    assert not reserve("call", 4) and not reserve("other", 2)
    assert list(available.values()) == [96, 26, 16, 1]
    settle("call", 3)
    settle("call", 3)
    assert list(available.values()) == [97, 27, 17, 2]
    assert sum(paid.values()) == 3
    print("Scheduler and four-scope budget examples passed")


if __name__ == "__main__":
    check()
