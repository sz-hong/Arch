"""Stage 34. Typed cross-department review via synthetic TLS and a disposable Core."""

import json
import os
from pathlib import Path
import re
import sys

from check_planning import wait
from check_oversight import act, feed
from check_training import org


def delivery(prompt):
    key = re.search(r"職責代號 ([a-z]+)", prompt)[1]
    sources = [dict(node=k, digest=d) for k, d in re.findall(r"來源代號 ([a-z]+) ([0-9a-f]{64})", prompt)]
    if key == "marketing" and "第 1 次" in prompt:
        sources[0]["digest"] = "0" * 64
    data = dict(
        summary="小型商店優先選擇月繳方案" if key == "market" else "按月收費可降低初期門檻",
        basis="訪談紀要僅留在市場部門" if key == "market" else "採用三個合成樣本估算",
        caveat="尚未納入年度折扣方案",
        test="逐筆核算各月的訂閱費用",
        risk="low",
        facts=(
            [dict(metric="monthly_price_twd", value=199 if key == "market" else 299)]
            if key in ("market", "research")
            else []
        ),
        sources=sources,
    )
    if "未定案" in prompt:
        data["risk"] = "high"
    if "缺件" in prompt:
        data["approval"] = True
    return json.dumps(data, ensure_ascii=False)


def remote(r, cli, restart, endpoint, bind, received, connect):
    p = r("project", "project.create", name="Orbit Commerce")["project_id"]
    r("gm", "session.create", project_id=p)
    model = r(
        "profile",
        "profile.create",
        kind="chat_completions",
        model="sample",
        endpoint=endpoint,
        limits=dict(
            context_tokens=16384,
            max_output_tokens=1024,
            input_micro_per_million=1000000,
            output_micro_per_million=2000000,
            price_version="test",
        ),
    )["profile_id"]
    bind(model)
    keys = ["market", "research", "product", "marketing", "qa"]
    for key, name in zip(keys, ["Mira", "Alex", "Iris", "Kai", "Jay"]):
        org(r, key, "establish", name=name, template=key, placement=dict(project_id=p, profile_id=model))
    r(
        "fund",
        "limits.set",
        period=r("period", "system.status")["period"],
        max_active=2,
        limit_usd_micro=500000,
    )
    r("go", "system.resume", reason="合成測試")

    def create(tag, text):
        goal = dict(project_id=p, goal=text)
        old = r("old", "plan.preview", **goal)
        goal["team_review"] = True
        draft = r("draft", "plan.preview", **goal)
        assert draft["team_review"] and draft["contract"] == "arch.delivery.v1"
        r("stale" + tag, "plan.create", "plan_stale", request=goal, preview_hash=old["preview_hash"])
        payload = dict(request=goal, preview_hash=draft["preview_hash"])
        result = r(tag, "plan.create", **payload)
        assert result == r(tag, "plan.create", **payload)
        ref = dict(project_id=p, plan_id=result["plan_id"])
        wait(r, ref, lambda x: all(n["state"] == "approval" for n in x["nodes"][:2]))
        return ref

    ref = create("launch", "評估小型商店的訂閱方案與上市計畫")
    r("foreign", "plan.get", "not_found", project_id=model, plan_id=ref["plan_id"])

    def decide(tag, kind, **fields):
        action = dict(kind=kind, **fields)
        rev = r("read", "plan.get", **ref)["revision"]
        return r(tag, "plan.decide", **ref, revision=rev, action=action)

    approvals = {}

    def run(key, expected):
        i = keys.index(key)
        cur = wait(r, ref, lambda x: x["nodes"][i]["state"] == "approval")
        count = len(cur["nodes"][i]["attempts"])
        quote = r("quote", "plan.quote", **ref, node=key)
        assert "arch.delivery.v1" in str(quote["messages"]), quote
        if count:
            old = approvals[(ref["plan_id"], key)]
            assert old != quote["approval"]
            r(
                "expired" + str(len(received)),
                "plan.decide",
                "approval_required",
                **ref,
                revision=cur["revision"],
                action=dict(kind="authorize", node=key, approval=old),
            )
        approvals[(ref["plan_id"], key)] = quote["approval"]
        decide("send" + str(len(received)), "authorize", node=key, approval=quote["approval"])
        result = wait(
            r, ref, lambda x: len(x["nodes"][i]["attempts"]) > count and x["nodes"][i]["state"] != "submitted"
        )
        node = result["nodes"][i]
        assert node["state"] == expected, node
        return node["attempts"][-1]

    market = run("market", "verified")
    v = market["review"]
    assert v["outcome"] == "pass" and v["lead"] == "Mira" and v["qa"] and v["lead_id"] != v["qa_id"]
    assert (
        r("performance", "performance.get", project_id=p, session_id=market["session_id"])["real"]["accepted"]
        == 0
    )
    conflict = run("research", "review")["review"]
    assert conflict["reason"] == "metric_conflict" and conflict["detail"]["conflict"] == dict(
        node="market", metric="monthly_price_twd", previous=199, current=299
    )
    assert any(
        e["kind"] == "team.reviewed" and e["node_reason"] == "metric_conflict"
        for e in feed(r, scope="open")["items"]
    )
    assert r("check", "plan.get", **ref)["nodes"][2]["state"] == "waiting"
    if "--studio" in sys.argv:
        studio(cli, connect, "conflict")
    decide("release", "verify", node="research")
    product = run("product", "verified")
    assert [h["mode"] for h in product["handoffs"]] == ["summary", "owner"]
    message = str(received[-1])
    assert "小型商店優先" in message and "訪談紀要" not in message and "採用三個" in message
    first = run("marketing", "approval")
    assert first["review"]["outcome"] == "return" and first["review"]["reason"] == "qa_mismatch"
    assert "小型商店優先" not in str(received[-1]) and len(received) == 4
    assert run("marketing", "verified")["attempt"] == 2 and "退回理由" in str(received[-1])
    qa = run("qa", "verified")
    assert qa["review"]["lead"] == "Jay" and qa["review"]["qa_id"] is None
    current = wait(r, ref, lambda x: x["state"] == "review")
    assert current["reworks"] == 1 and current["briefing"] == dict(
        handoffs=6, passed=4, released=1, owner=0, held=0, simulated=0, issues=[]
    )
    assert len(received) == 6
    if "--studio" in sys.argv:
        studio(cli, connect, "handoff")
    restart(clean=True)
    assert r("saved", "plan.get", **ref) == current
    decide("accept", "accept")
    assert r("end", "plan.get", **ref)["state"] == "accepted"
    ref = create("risk", "產品上市條件未定案")
    assert run("market", "review")["review"]["reason"] == "risk_review"
    ref = create("bad", "產品上市資料缺件")
    assert run("market", "approval")["review"]["reason"] == "invalid_delivery"
    assert run("market", "review")["review"]["outcome"] == "owner"
    ref = create("suspended", "上市前核對")
    act(r, "freeze", agent_id=v["qa_id"])
    assert run("market", "review")["review"]["reason"] == "review_unavailable"
    assert len(received) == 10
    print("Stage 34 digest checks, restricted sharing, conflict, retry limits, audit and recovery OK")


def studio(cli, connect, stage):
    from check_studio import expect, run

    def exercise(page):
        connect(page, cli)
        page.set_viewport_size(dict(width=1440, height=990))
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        panel = page.locator(".planning")
        report = panel.locator(".teamReport")
        detail = panel.locator(".planDetail")
        receipt = detail.locator(".teamReceipt")
        if stage == "conflict":
            report.get_by_role("button", name="成本估算").click()
            expect(receipt).to_contain_text("指標衝突")
            expect(report).to_contain_text("199 ／ 本次 299")
        else:
            panel.locator('[data-step="product"]').click()
            expect(receipt).to_contain_text("限摘要、限制與指標")
            expect(receipt).to_contain_text("Owner 核准全文")
            expect(report).to_contain_text("交接 6")
        receipt.evaluate("e=>e.scrollIntoView({block:'nearest'})")
        if folder := os.getenv("ARCH_DELIVERY_SHOTS"):
            page.screenshot(path=str(Path(folder) / f"{stage}.png"))
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=820))
            for item in ["dialog", ".planDetail", ".teamReport", ".teamReceipt"]:
                assert page.locator(item).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), item
        if stage == "conflict":
            panel.get_by_role("button", name="核對成果").click()
            expect(panel.locator(".planConfirm")).to_contain_text("引用全文")
        else:
            panel.get_by_role("button", name="新增計畫").click()
            control = panel.get_by_role("checkbox", name="啟用跨部門")
            text = panel.get_by_label("專案目標")
            text.fill("產品上市")
            expect(control).not_to_be_checked()
            control.check()
            text.fill("小型商店產品上市")
            expect(control).not_to_be_checked()
            control.check()
            expect(panel.get_by_role("checkbox", name="目標可公開")).not_to_be_checked()
            panel.get_by_role("button", name="預覽分工").click()
            expect(panel.locator(".govPreview")).to_contain_text("arch.delivery.v1")

    run(exercise)
