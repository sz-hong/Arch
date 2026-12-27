"""Check the work item and review handoff in a GitHub PR, without running PR code."""
import json
import os
import re
import sys
from pathlib import Path

TYPES = ("feat", "fix", "refactor", "test", "docs", "perf", "build", "ci", "chore", "revert", "security")
FIELDS = ("工作項目", "變更範圍", "驗收條件", "測試證據", "風險與回復", "審查紀錄")


def errors(title, body):
    match = re.fullmatch(r"\[([a-z]+)\]\s+(.+)", title.strip())
    if not match or match[1] not in TYPES or re.search(r"\[(?:" + "|".join(TYPES) + r")\]", match[2]):
        yield "標題請指定單一工作類型，例如 [fix] 修正部署設定變更後的驗收判斷"
    body = re.sub(r"<!--.*?-->", "", body, flags=re.S)
    chunks = re.split(r"^##[ \t]+(.+?)\s*$", body, flags=re.M)
    headings = chunks[1::2]
    for name in FIELDS:
        if headings.count(name) != 1:
            yield f"需要一個「{name}」段落"
            continue
        content = chunks[2 + 2 * headings.index(name)].strip()
        if not content or content.lower() in {"todo", "tbd", "待填", "..."}:
            yield f"請填寫「{name}」"
        if name == "審查紀錄" and not all(role in content for role in ("部門主管", "總經理")):
            yield "請保留部門主管和總經理的審查欄位"


def test():
    template = (Path(__file__).resolve().parents[1] / ".github/pull_request_template.md").read_text()
    title = "[feat] 工作項目審查"
    assert len(list(errors(title, template))) == 5
    valid = re.sub(r"<!--.*?-->", "測試說明", template, flags=re.S)
    for kind in TYPES:
        assert not list(errors(f"[{kind}] 工作項目審查", valid))
    assert list(errors("多個變更", valid))
    assert list(errors("[feat] 登入 [fix] 結帳", valid))
    assert list(errors(title, valid + "\n## 工作項目\n第二項"))
    assert list(errors(title, valid.replace("總經理", "作者")))
    assert list(errors(title, valid.replace("## 測試證據", "## 其他")))
    print("PR template, work types, missing evidence and review roles OK")


if __name__ == "__main__":
    if sys.argv[1:] == ["--test"]:
        test()
    else:
        pr = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["pull_request"]
        issues = list(errors(pr["title"], pr.get("body") or ""))
        for issue in issues:
            print("::error::" + issue)
        sys.exit(bool(issues))
