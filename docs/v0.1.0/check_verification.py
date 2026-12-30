"""Synthetic acceptance-contract examples, without model or tool calls."""
from dataclasses import dataclass, replace
from itertools import product

REQUIRED = (
    {"id": "amount", "check": "annual_to_monthly@1", "expected_minor": 10000},
    {"id": "terms", "check": "billing_period@1", "expected": "annual"},
    {"id": "unknown", "check": "missing_currency@1", "expected": "needs_input"},
)


@dataclass(frozen=True)
class Evidence:
    fingerprint: str
    result: str
    valid: bool = True


@dataclass(frozen=True)
class Review:
    snapshot: str
    reviewer: str
    result: str


def verdict(required, evidence, *, blocked=False, review_needed=False,
            review=None, snapshot="v1", authors=("author",), eligible=("qa",),
            remaining=2):
    """Inputs represent Core-validated facts, including the current evidence snapshot."""
    if blocked or not required:
        return "blocked"
    results = set()
    for key, fingerprint in required.items():
        item = evidence.get(key)
        if not item or not item.valid or item.fingerprint != fingerprint:
            results.add("missing")
        else:
            results.add(item.result)
    failure = "rework" if remaining > 0 else "escalate"
    if "fail" in results:
        return failure
    if results != {"pass"}:
        return "needs_evidence"
    if review_needed:
        if (not review or review.snapshot != snapshot or review.reviewer in authors
                or review.reviewer not in eligible):
            return "review_required"
        return {"pass": "verified", "fail": failure, "conflict": "escalate"}.get(
            review.result, "review_required")
    return "verified"


def check():
    rules = {rule["id"]: rule for rule in REQUIRED}
    required = {key: key + "@1" for key in rules}
    actual = {"amount": 120000 // 12, "terms": "monthly", "unknown": "needs_input"}
    evidence = {}
    for key, rule in rules.items():
        expected = rule["expected_minor"] if key == "amount" else rule["expected"]
        evidence[key] = Evidence(required[key], "pass" if actual[key] == expected else "fail")
    assert verdict(required, evidence) == "rework"
    assert verdict(required, evidence, remaining=0) == "escalate"
    assert verdict(required, evidence, blocked=True) == "blocked"
    required["terms"] = "terms@2"
    assert verdict(required, evidence) == "needs_evidence"
    evidence["terms"] = Evidence("terms@2", "pass")
    assert verdict(required, evidence) == "verified"
    assert verdict({}, {}) == "blocked"
    for key, item in evidence.items():
        invalid = {**evidence, key: replace(item, valid=False)}
        assert verdict(required, invalid) == "needs_evidence"
    approved = Review("v1", "qa", "pass")
    for review in (None, replace(approved, snapshot="old"), replace(approved, reviewer="other"),
                   replace(approved, reviewer="author")):
        assert verdict(required, evidence, review_needed=True, review=review,
                       eligible=("author", "qa")) == "review_required"
    assert verdict(required, evidence, review_needed=True, review=approved) == "verified"
    assert verdict(required, evidence, review_needed=True,
                   review=replace(approved, result="conflict")) == "escalate"
    for values in product(("pass", "fail", "timeout"), repeat=len(required)):
        items = {k: Evidence(required[k], v) for k, v in zip(required, values)}
        result = verdict(required, items, review_needed=True, review=approved)
        assert (result == "verified") == all(v == "pass" for v in values)
    print("Verification examples OK (pricing, revision, review, rework, 27 result combinations)")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python optimization flags")
    check()
