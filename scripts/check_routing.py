"""Stage 32. Real Core, isolated keyring and two synthetic TLS protocols."""

import json
import os
import sys
from pathlib import Path
from check_planning import wait


def respond(server, body, received):
    assert body["stream"] and body["store"] is False and body["model"] == "swift"
    assert body["max_output_tokens"] == 32 and "messages" not in body
    received.append(body["input"])
    server.send_response(200)
    server.send_header("Content-Type", "text/event-stream")
    server.end_headers()

    def emit(event, **data):
        server.wfile.write(
            ("event: " + event + "\ndata: " + json.dumps(dict(type=event, **data)) + "\n\n").encode()
        )

    emit("response.created")
    emit("response.output_text.delta", delta="茶🍵", output_index=0, content_index=0)
    emit(
        "response.completed",
        response=dict(
            status="completed",
            model="swift-v2",
            output=[dict(type="message", role="assistant", content=[dict(type="output_text", text="茶🍵")])],
            usage=dict(input_tokens=17, output_tokens=2, total_tokens=19),
        ),
    )


def remote(request, cli, restart, endpoint, bind, received, connect):
    p = request("project", "project.create", name="Orbit Commerce")["project_id"]
    request("gm", "session.create", project_id=p)

    def profile(key, price, responses=False):
        profile = request(
            key,
            "profile.create",
            kind="responses" if responses else "chat_completions",
            model="swift" if responses else "sample",
            endpoint=endpoint.replace("chat/completions", "responses") if responses else endpoint,
            limits=dict(
                context_tokens=8192,
                max_output_tokens=32,
                input_micro_per_million=price,
                output_micro_per_million=2000000,
                price_version="test",
            ),
        )["profile_id"]
        if key != "missing":
            bind(profile)
        return profile

    base = profile("base", 2000000)
    alt = profile("alternate", 1000000, True)
    missing = profile("missing", 500000)
    request(
        "team",
        "org.change",
        revision=0,
        plan=dict(
            action="establish", name="Mira", template="market", placement=dict(project_id=p, profile_id=base)
        ),
    )
    request("go", "system.resume", reason="test")
    request(
        "fund",
        "limits.set",
        period=request("s", "system.status")["period"],
        max_active=1,
        limit_usd_micro=200000,
    )
    goal = dict(project_id=p, goal="規劃訂閱服務的產品上市與行銷活動")
    draft = request("preview", "plan.preview", **goal)
    plan = request("create", "plan.create", request=goal, preview_hash=draft["preview_hash"])
    ref = dict(project_id=p, plan_id=plan["plan_id"])
    ready = wait(request, ref, lambda x: x["nodes"][1]["state"] == "verified")
    scope = dict(project_id=p, session_id=ready["nodes"][0]["session_id"])

    def read():
        return request("routes", "routing.get", **scope)

    def quote():
        return request("quote", "plan.quote", **ref, node="market")

    def authorize(key, q, plan, error=None):
        return request(
            key,
            "plan.decide",
            error,
            **ref,
            revision=plan["revision"],
            action=dict(kind="authorize", node="market", approval=q["approval"]),
        )

    def change(key, mode, ids, revision, error=None):
        return request(
            key,
            "routing.set",
            error,
            **scope,
            mode=mode,
            revision=revision,
            candidates=[dict(profile_id=i, tier=2 if i == base else 1) for i in ids],
            reason="一般工作優先節省費用，重做時提高能力要求",
        )

    assert read()["policy"]["revision"] == 0 and quote()["profile_id"] == base
    request(
        "wrong", "routing.get", "not_found", project_id=scope["session_id"], session_id=scope["session_id"]
    )
    change("dupes", "quality", [alt, alt], 0, "invalid_request")
    change("local", "locked", ["missing"], 0, "invalid_request")
    v = change("lock", "locked", [alt], 0)["revision"]
    old = quote()
    assert old["profile_id"] == alt and old["reserved"] == 8256
    change("stale", "fixed", [], 0, "routing_stale")
    v = change("route", "economy", [base, alt], v)["revision"]
    authorize("stale-quote", old, ready, "approval_required")
    args = dict(**scope, profile_id=alt, prompt="私人對話", max_output_tokens=32)
    request("direct", "run.estimate", "not_found", **args)
    request("forged", "run.estimate", "experiment_denied", **args, context=dict(route_revision=v))
    assert quote()["profile_id"] == alt and not received
    from check_oversight import act, feed

    gm = feed(request)["gm"]
    act(request, "freeze", agent_id=gm)
    request("suspended", "plan.quote", "agent_suspended", **ref, node="market")
    act(request, "restore", agent_id=gm)
    board = request("board", "operations.get", project_id=p)
    assert board["forecast"] == 16448 + 3  # Three later steps use the synthetic model.

    def cap(key, revision, amount):
        return request(
            key,
            "operations.set",
            project_id=p,
            revision=revision,
            priority=1,
            suspended=False,
            cap=amount,
            reason="比對路由預留",
        )["revision"]

    rev = cap("tight", board["revision"], 8255)
    limited = quote()
    assert limited["approval"] is None and all(
        x["reason"] == "project_budget" for x in limited["route"]["candidates"]
    )
    cap("loose", rev, 170000)
    v = change("fail", "economy", [base, alt, missing], v)["revision"]
    first = quote()
    assert first["profile_id"] == missing
    authorize("try", first, ready)
    failed = wait(request, ref, lambda x: x["nodes"][0]["state"] == "blocked")
    assert failed["nodes"][0]["reason"] == "credential_missing" and not received

    def retry(key, plan):
        request(
            key,
            "plan.decide",
            **ref,
            revision=plan["revision"],
            action=dict(kind="rework", node="market", reason="再次檢查上市條件", replace=False),
        )
        return wait(request, ref, lambda x: x["nodes"][0]["state"] == "approval")

    ready = retry("retry", failed)
    q = quote()
    assert q["route"]["candidates"][2]["reason"] == "cooldown" and q["profile_id"] == alt and not received, q
    if "--studio" in sys.argv:
        studio(cli, connect)
        v = read()["policy"]["revision"]
        q = quote()
    authorize("approved", q, ready)
    review = wait(request, ref, lambda x: x["nodes"][0]["state"] in ("review", "blocked"))
    a = review["nodes"][0]["attempts"][-1]
    assert a["actual"] == 21 and a["output"] == "茶🍵" and a["model"] == "swift", a
    assert received == [q["messages"]]
    assert read()["history"][0]["decision"] == q["route"]
    event = next(x for x in feed(request, scope="gm")["items"] if x["kind"] == "run.routed")
    assert event["profile_id"] == alt and event["gm_id"] == gm
    assert request("proof", "run.get", project_id=p, run_id=a["run_id"])["routing"]["selected"] == alt
    assert request("actual", "operations.get", project_id=p)["plans"][0]["nodes"][0]["model"] == "swift"
    ready = retry("upgrade", review)
    q = quote()
    assert (
        q["route"]["tier"] == 2
        and q["profile_id"] == base
        and q["route"]["candidates"][1]["reason"] == "tier"
    ), q
    v = change("pin", "locked", [alt], v)["revision"]
    assert quote()["approval"] is None
    authorize("none", q, ready, "route_unavailable")
    v = change("restore", "fixed", [], v)["revision"]
    assert quote()["profile_id"] == base and quote()["route"] is None
    restart(clean=True)
    assert len(read()["history"]) == 2 and len(received) == 1
    # A queued paid job must lose its reservation if the mandate changes.
    request("resume2", "system.resume", reason="繼續測試")
    request(
        "stop-queue",
        "limits.set",
        period=request("s", "system.status")["period"],
        max_active=0,
        limit_usd_micro=200000,
    )
    v = change("revoke-test", "quality", [alt, base], v)["revision"]
    request("disable", "profile.disable", profile_id=alt)
    quoted = quote()
    assert quoted["route"]["candidates"][0]["reason"] == "disabled"
    authorize("queued", quoted, ready)
    assert request("held", "operations.get", project_id=p)["held"] == 16448
    v = change("revoke", "fixed", [], v)["revision"]
    assert request("released", "operations.get", project_id=p)["held"] == 0 and len(received) == 1
    # Generate real first-attempt receipts. Rework and failed runs must not count.
    request(
        "start-queue",
        "limits.set",
        period=request("s", "system.status")["period"],
        max_active=1,
        limit_usd_micro=200000,
    )
    for i in range(4):
        goal["goal"] = f"產品上市第 {i+1} 期"
        draft = request("draft", "plan.preview", **goal)
        ref["plan_id"] = request(
            f"plan-{i}", "plan.create", request=goal, preview_hash=draft["preview_hash"]
        )["plan_id"]
        ready = wait(request, ref, lambda x: x["nodes"][1]["state"] == "verified")
        assert ready["nodes"][0]["session_id"] == scope["session_id"]
        if i == 3:
            break
        authorize(f"baseline-{i}", quote(), ready)
        reviewed = wait(request, ref, lambda x: x["nodes"][0]["state"] == "review")
        rid = reviewed["nodes"][0]["attempts"][0]["run_id"]
        request(
            f"pass-{i}",
            "performance.review",
            **scope,
            run_id=rid,
            revision=0,
            verdict="pass",
            causes=[],
            reason="結果正確",
        )
    fresh = profile("fresh", 1000000, True)
    v = change("promote", "quality", [fresh, base], v)["revision"]
    picked = quote()
    stats = picked["route"]["candidates"][1]
    assert (
        picked["profile_id"] == base
        and stats["reported"] == "sample-v3"
        and stats["score"] == 800
        and stats["reviewed"] == 3
    ), stats
    change("economy", "economy", [fresh, base], v)
    assert quote()["profile_id"] == fresh and len(received) == 4
    print("Stage 32 policy isolation, stale consent, cooldown, escalation, Responses and receipts OK")


def studio(cli, connect):
    from check_studio import expect, run

    def exercise(page):
        connect(page, cli)
        page.locator(".bottom").get_by_text("任務規劃", exact=True).click()
        panel = page.locator(".planning")

        def click(label):
            panel.get_by_role("button", name=label, exact=True).click()

        def shot(name, selector):
            panel.locator(selector).first.evaluate("(el)=>el.scrollIntoView({block:'start'})")
            if folder := os.getenv("ARCH_ROUTING_SHOTS"):
                page.screenshot(path=str(Path(folder) / f"{name}.png"))

        click("模型路由")
        editor = panel.locator(".routeEditor")
        expect(editor.get_by_label("選擇策略")).to_have_value("economy")
        expect(editor.locator(":scope > article")).to_have_count(3 + 2)  # Includes the synthetic models.
        shot("policy", ".routeEditor")
        editor.get_by_label("變更理由").fill("核對成本上限與候選模型")
        click("儲存路由")
        expect(editor).to_have_count(0)
        click("檢查派送內容")
        evidence = panel.locator(".routeEvidence")
        expect(evidence).to_contain_text("故障冷卻中")
        expect(evidence.locator('[data-selected="true"]')).to_contain_text("swift")
        shot("routing", ".routeEvidence")
        for width in (720, 390):
            page.set_viewport_size(dict(width=width, height=860))
            for selector in (".planDetail", ".planConfirm", ".routeEvidence"):
                assert panel.locator(selector).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), selector
        click("返回")

    run(exercise)
