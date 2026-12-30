"""Synthetic QA style composition from docs/organization.md, using approved inputs."""

OPTIONS = {
    "focus": {"boundary", "regression", "duplicate_charge"},
    "report": {"steps", "table"},
}


def compose(department, role, approved, task):
    result = {}
    for layer in (department, role, approved, task):
        for key, value in layer.items():
            if key not in OPTIONS or value not in OPTIONS[key]:
                raise ValueError(key)
            result[key] = value
    return result


def check():
    qa = {"focus": "boundary", "report": "table"}
    tester = {"report": "steps"}
    baseline = {"focus": "boundary", "report": "steps"}
    assert compose(qa, tester, {}, {}) == baseline
    alex = {"focus": "regression"}
    incident = {"focus": "duplicate_charge"}
    assert compose(qa, tester, alex, incident) == {**baseline, **incident}
    assert compose(qa, tester, alex, {}) == {**baseline, **alex}
    assert compose(qa, tester, {}, {}) == baseline
    for patch in ({"grant": "admin"}, {"required": []}, {"focus": "skip_checks"}):
        try:
            compose(qa, tester, alex, patch)
        except ValueError:
            continue
        raise AssertionError("unexpected style override")
    print("Style examples passed")


if __name__ == "__main__":
    check()
