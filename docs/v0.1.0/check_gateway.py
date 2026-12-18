"""Pure policy examples. No network requests, credentials or model calls."""
from dataclasses import dataclass, replace


@dataclass(frozen=True)
class Route:
    model: str
    features: frozenset
    local_verified: bool
    cost: int


def recover(error, original, candidates, *, required, balances, local_only,
            multi=False, remaining=1, locked=False, blocked=False):
    # Caller supplies preauthorized, available routes and remaining time/attempts.
    if blocked:
        return "stop"
    if error in {"unknown", "partial", "billing_unknown"}:
        return "reconcile"
    if not multi or error != "transient_unsent" or remaining <= 0:
        return "pause"
    for route in candidates:
        if locked and route.model != original:
            continue
        if local_only and not route.local_verified:
            continue
        if required <= route.features and route.cost <= min(balances):
            return "retry" if route.model == original else "switch"
    return "pause"


def trial_action(route, required, *, allowed, current, sufficient, settled,
                 quality_ok, within_cap, cheaper):
    """Example for a cost-saving trial with a still-valid baseline."""
    if not (allowed and current and required <= route.features):
        return "exclude"
    if not quality_ok or not within_cap:
        return "rollback"
    if not (sufficient and settled and cheaper):
        return "keep"
    return "promote"


def check():
    home = Route("a", frozenset({"text", "stream"}), True, 0)
    backup = replace(home, model="b", local_verified=False, cost=4)

    policy = dict(allowed=True, current=True, sufficient=True, settled=True,
                  quality_ok=True, within_cap=True, cheaper=True)
    assert trial_action(backup, {"text"}, **policy) == "promote"
    assert trial_action(backup, {"tools"}, **policy) == "exclude"
    for key, expected in (("allowed", "exclude"), ("current", "exclude"),
                          ("quality_ok", "rollback"), ("within_cap", "rollback"),
                          ("sufficient", "keep"), ("settled", "keep"), ("cheaper", "keep")):
        assert trial_action(backup, {"text"}, **{**policy, key: False}) == expected

    def test(routes, error="transient_unsent", local=False, **options):
        return recover(error, "a", routes, required=home.features,
                       balances=(100, 30, 20, 4), local_only=local, **options)

    assert test([home]) == "pause"
    assert test([home], multi=True) == "retry"
    assert test([backup], multi=True) == "switch"
    assert test([backup], multi=True, locked=True) == "pause"
    assert test([backup], multi=True, local=True) == "pause"
    assert test([backup, home], multi=True, local=True) == "retry"
    assert test([replace(backup, cost=5)], multi=True) == "pause"
    assert test([replace(backup, features=frozenset({"text"}))], multi=True) == "pause"
    assert test([home], multi=True, remaining=0) == "pause"
    assert test([home], multi=True, blocked=True) == "stop"
    for error in ("unknown", "partial", "billing_unknown"):
        assert test([backup], error, multi=True) == "reconcile"
    for error in ("401", "403", "429", "5xx", "refusal", "other"):
        assert test([home, backup], error, multi=True) == "pause"
    print("Gateway trial, routing and recovery examples passed")


if __name__ == "__main__":
    check()
