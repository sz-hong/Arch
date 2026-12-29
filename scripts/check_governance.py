"""Stage 33. Disposable PostgreSQL, synthetic TLS endpoint, no real credentials."""

import os
from pathlib import Path
import sys
from check_planning import wait
from check_oversight import feed, act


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
            context_tokens=8192,
            max_output_tokens=32,
            input_micro_per_million=1000000,
            output_micro_per_million=2000000,
            price_version="test",
        ),
    )["profile_id"]
    bind(model)
    from check_training import org
    head = org(r, "head", "establish", template="finance", name="Sam", placement=dict(project_id=p))
    parent = dict(project_id=p, session_id=head["session_id"])
    r(
        "team",
        "org.change",
        revision=r("org", "org.snapshot")["revision"],
        plan=dict(
            action="establish", parent_id=head["department_id"], name="Mira", template="market", placement=dict(project_id=p, profile_id=model)
        ),
    )
    period = r("status", "system.status")["period"]

    def slots(key, n):
        r(key, "limits.set", period=period, max_active=n, limit_usd_micro=200000)

    slots("fund", 1)
    r("go", "system.resume", reason="合成測試")

    def preview(text, public=True):
        goal = dict(project_id=p, goal=text, public_goal=public)
        return goal, r("draft", "plan.preview", **goal)

    def create(key, text, public=True):
        goal, draft = preview(text, public)
        payload = dict(request=goal, preview_hash=draft["preview_hash"])
        plan = r(key, "plan.create", **payload)
        assert r(key, "plan.create", **payload) == plan
        return dict(project_id=p, plan_id=plan["plan_id"])

    def market(ref, state):
        data = wait(
            r,
            ref,
            lambda x: x["nodes"][0]["state"] in ("review", "approval", "blocked")
            and x["nodes"][1]["state"] == "verified",
        )
        node = data["nodes"][0]
        assert node["state"] == state, node
        return node

    first = create("first", "電商產品上市")
    node = market(first, "approval")
    scope = dict(project_id=p, session_id=node["session_id"])

    def read():
        return r("governance", "governance.get", **scope)

    assert read()["revision"] == 0 and not read()["active"] and not received
    r("foreign", "governance.get", "not_found", project_id=model, session_id=node["session_id"])

    def route(key, v):
        return r(
            key,
            "routing.set",
            **scope,
            revision=v,
            mode="economy",
            candidates=[dict(profile_id=model, tier=1)],
            reason="市場調查",
        )["revision"]

    z = route("route", 0)

    def policy(key, limit, cap=50000, error=None, **changes):
        params = dict(
            **scope,
            revision=read()["revision"],
            period=period,
            cap=cap,
            auto_limit=limit,
            route_revision=z if limit else 0,
            reason="公開市場研究限定",
        )
        params.update(changes)
        return r(key, "governance.set", error, **params)

    policy("no-project", 8256, error="delegation_denied")
    r(
        "cap",
        "operations.set",
        project_id=p,
        revision=0,
        cap=100000,
        priority=1,
        suspended=False,
        reason="測試額度",
    )
    policy("old", 8256, error="governance_stale", period="2000-01")
    policy("limit", 8255)
    policy("stale", 8256, error="governance_stale", revision=0)
    assert not preview("含內部機密的市場分析")[1]["nodes"][0].get("delegation")
    assert not preview("一般市場分析", False)[1]["nodes"][0].get("delegation")
    small = market(create("small", "公開市場研究"), "approval")
    assert small["reason"] == "auto_limit" and read()["held"] == 0 and not received, small
    goal, draft = preview("公開評估市場需求")
    assert draft["nodes"][0]["delegation"]["limit"] == 8255
    policy("enable", 8256)
    r("bad-preview", "plan.create", "plan_stale", request=goal, preview_hash=draft["preview_hash"])
    assert market(first, "approval")["attempt"] == 0
    if "--studio" in sys.argv:
        studio(cli, connect)
    ref = create("public", "公開評估市場需求")
    result = market(ref, "review")
    run = result["attempts"][0]
    assert run["delegated"] and run["actual"] == 21 and len(received) == 1
    assert len(received[0]) == 2 and "公開評估市場需求" in str(received[0])
    proof = r("proof", "run.get", project_id=p, run_id=run["run_id"])["delegation"]
    assert proof["revision"] == read()["revision"] and proof["limit"] == 8256
    assert read()["spent"] == 21 and read()["held"] == 0
    current = r("active", "plan.get", **ref)
    r(
        "return",
        "plan.decide",
        **ref,
        revision=current["revision"],
        action=dict(kind="rework", node="market", reason="需補充資料", replace=False),
    )
    assert market(ref, "approval")["attempt"] == 1 and len(received) == 1
    policy("tiny", 0, 20, "department_budget")
    policy("hard", 0, 8256)
    q = r("quote", "plan.quote", **first, node="market")
    assert q["approval"] is None and q["route"]["candidates"][0]["reason"] == "department_budget", q
    # A looser child policy cannot exceed its parent. The department
    # balances include descendants, but project charges remain single entries.
    def parent_policy(key, cap, error=None):
        state = r("balance", "governance.get", **parent)
        r(key, "governance.set", error, **parent, revision=state["revision"], period=period,
          cap=cap, auto_limit=0, route_revision=0, reason="合成部門預算")

    assert r("parent", "governance.get", **parent)["spent"] == 21
    parent_policy("below-spent", 20, "department_budget")
    parent_policy("ancestor-limit", 8276)
    policy("again", 8256)
    assert read()["department_remaining"] == 8255
    q = r("ancestor-quote", "plan.quote", **first, node="market")
    assert q["approval"] is None and q["route"]["candidates"][0]["reason"] == "department_budget", q
    parent_policy("ancestor-exact", 8277)
    slots("park", 0)
    queued = create("queued", "公開分析公開商品")
    wait(r, queued, lambda x: x["nodes"][0]["state"] == "submitted")
    assert read()["held"] == 8256
    assert read()["department_remaining"] == 0
    assert r("reserved", "governance.get", **parent)["held"] == 8256
    parent_policy("below-held", 8276, "department_budget")
    policy("revoke", 0)
    assert read()["department_remaining"] == 8256
    parent_policy("raise-parent", 50000)
    assert read()["held"] == 0 and len(received) == 1
    slots("continue", 1)
    assert market(queued, "blocked")["attempts"][0]["state"] == "cancelled"
    policy("renew", 8256)
    z = route("new-route", z)
    assert not read()["active"]
    assert not preview("公開市場調查")[1]["nodes"][0].get("delegation")
    policy("fresh", 8256)
    market(create("changed", "版本異動的公開市場研究"), "review")
    alert = next(x for x in feed(r, scope="open")["items"] if x["kind"] == "governance.alert")
    assert alert["decision"] == "model_changed" and alert["actor"] == "oversight", alert
    assert market(create("stop", "公開市場研究"), "approval")["reason"] == "delegation_review"
    assert len(received) == 2
    act(r, "close", seq=alert["seq"])
    policy("warn", 8256, 8298)
    market(create("high", "版本異動後的公開高用量研究"), "review")
    warning = next(x for x in feed(r, scope="open")["items"] if x["kind"] == "governance.alert")
    assert warning["decision"] == "department_warning" and warning["actual"] == 7004, warning
    restart(clean=True)
    assert read()["spent"] == 7046 and len(received) == 3
    assert any(x["seq"] == warning["seq"] for x in feed(r, scope="open")["items"])
    print("Stage 33 public scope, cumulative caps, revocation, model drift veto and recovery OK")


def studio(cli, connect):
    from check_studio import expect, run

    def exercise(page):
        connect(page, cli)
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        panel = page.locator(".planning")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def shot(name):
            if folder := os.getenv("ARCH_GOVERNANCE_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        def narrow(selector):
            for width in (720, 390):
                page.set_viewport_size(dict(width=width, height=820))
                for item in ["dialog", ".planDetail", selector]:
                    assert page.locator(item).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), item
            page.set_viewport_size(dict(width=1440, height=950))

        click("部門預算與授權")
        editor = panel.locator(".governance")
        expect(editor.get_by_label("單次預留上限")).to_have_value("8256")
        editor.get_by_label("政策理由").fill("限公開市場研究，依計畫預覽授權")
        editor.evaluate("(el)=>el.scrollIntoView({block:'start'})")
        shot("budget")
        narrow(".governance")
        click("儲存並授權")
        expect(editor.get_by_role("status")).to_contain_text("已儲存部門政策")
        click("新增計畫")
        text = panel.get_by_label("專案目標")
        text.fill("評估月繳訂閱方案的公開市場需求")
        consent = panel.get_by_role("checkbox", name="目標可公開")
        expect(consent).not_to_be_checked()
        consent.check()
        text.fill("評估訂閱產品上市與公開市場需求")
        expect(consent).not_to_be_checked()
        consent.check()
        click("預覽分工")
        expect(panel.locator(".govPreview")).to_contain_text("sample · Chat")
        expect(panel.locator(".govPreview")).to_contain_text("$0.008256")
        expect(panel.get_by_role("button", name="確認分工並授權外送")).to_be_visible()
        shot("clearance")
        narrow(".govPreview")

    run(exercise)
