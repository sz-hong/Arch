"""Stage 44. Synthetic company, isolated PostgreSQL and Git, no provider accounts."""

import os
from pathlib import Path
import sys
import tempfile
import time
from check_storage import check
from check_research import team
from check_oversight import act, setup
from check_deployment import configure
from navigation import visit


def scenario(r, cli, restart):
    owner, eng = setup(r)
    p = owner["project_id"]
    q = r("q", "project.create", name="Other")["project_id"]
    configure(r, p)

    def info(project=p):
        return r("ls", "official.list", project_id=project)

    def state(key):
        return next(i["state"] for i in info()["items"] if i["entry"]["key"] == key)

    def request(key, action="review", session=eng["session_id"], approval=""):
        return dict(
            project_id=p,
            key=key,
            revision=state(key)["revision"],
            action=action,
            session_id=session,
            approval=approval,
        )

    def change(i, req, error=None):
        result = r("off-" + i, "official.change", error, **req)
        if not error:
            assert result == r("off-" + i, "official.change", **req)
        return result

    items = info()["items"]
    assert len(items) == 12 and sum(i["matched"] for i in items) == 8 and not items[-1]["matched"]
    indices = [i["state"]["snapshot"]["skills"] for i in items if i["entry"]["kind"] == "index"]
    assert len(indices) == 3 and all(rows for rows in indices)
    assert all(set(skill) == {"name", "type", "digest"} for rows in indices for skill in rows)
    change("index", request("render-index"), "official_blocked")
    key = "render-skill"
    change("fake", dict(request(key), url="https://example.invalid"), "invalid_request")
    change("fake", dict(request(key), key="unknown"), "invalid_request")
    change("none", request(key), "official_staff")
    team(r, p, "research", "Rhea")
    qa = team(r, p, "qa", "Quinn")
    ops = team(r, p, "devops", "Devon")
    change("gm", request(key, session=owner["session_id"]), "official_denied")
    change("cross", dict(request(key), project_id=q), "official_denied")
    reviewed = change("review", request(key))["review"]
    assert not reviewed["tools"] and reviewed["qa"]["name"] == "Quinn"
    pub = request(key, "publish", approval=reviewed["approval"])
    change("alter", dict(pub, session_id=ops["session_id"]), "official_stale")
    change("wrong", dict(pub, approval="0" * 64), "official_stale")
    act(r, "freeze", agent_id=qa["agent_id"])
    change("qa", pub, "official_staff")
    act(r, "restore", agent_id=qa["agent_id"])
    published = change("publish", pub)
    change("replay", pub, "official_stale")
    assert not info(q)["grants"] and info()["grants"][0]["bound"]
    scope = dict(project_id=p, session_id=eng["session_id"])
    other = dict(project_id=p, session_id=ops["session_id"])
    read = dict(**scope, binding_id=published["binding_id"], max_bytes=4096)
    assert "Blueprint" in r("load", "skill.load", **read)["body"]
    r(
        "escape",
        "skill.bind",
        "skill_denied",
        **other,
        skill_id=published["skill_id"],
        grant_ids=[],
        ttl_seconds=60,
    )
    r("foreign", "memory.get", "memory_denied", **other, source_id=published["source_id"])
    graph = r("memory", "memory.search", **scope, query=published["source_id"], limit=1, hops=1)
    assert [m["source_id"] for m in graph["items"]] == [published["source_id"], published["evidence_id"]]
    assert len(graph["edges"]) == 1
    restart(True)
    assert info()["grants"][0]["visible"]
    mcp = "cf-mcp"
    check = change("mcp-review", request(mcp))["review"]
    assert check["markdown"] is None
    doc = change("mcp", request(mcp, "publish", approval=check["approval"]))
    assert doc["skill_id"] is None and not r("mcps", "mcp.list", **scope)["items"]
    assert len(info()["grants"]) == 2
    r("pause", "system.pause", reason="驗證撤回")
    change("paused", request("vercel-api"), "paused")
    change("undo", request(key, "withdraw"))
    r("again", "system.resume", reason="驗證重放")
    r("load", "skill.load", "skill_denied", **read)
    for field in ["source_id", "evidence_id"]:
        r("gone", "memory.get", "memory_denied", **scope, source_id=published[field])
    assert len(info()["grants"]) == 1
    feed = r("feed", "oversight.list", project_id=p)["items"]
    item = next(i for i in feed if i["kind"] == "official.changed" and i["decision"] == "review")
    audit = r("audit", "oversight.get", seq=item["seq"])["official"]
    assert audit["qa"] == "Quinn" and audit["author"] == "Rhea" and "text" not in audit
    print("Official catalog, R&D/QA, digest, isolation, skill binding, graph, restart and withdrawal OK")
    if "--public" in sys.argv:
        # Optional public GET only. No account, credentials, project data or model call.
        for i in items:
            key = i["entry"]["key"]
            assert change("public-" + key, request(key, "sync", ""))["pending"]
            for _ in range(90):
                result = state(key)
                if not result["pending"]:
                    break
                time.sleep(0.15)
            assert result["action"] == "checked" and "error" not in result, result
            assert result["snapshot"]["compatible"] and result["snapshot"]["origin"] == "remote"
            if key.endswith("-index"):
                assert result["snapshot"]["skills"]
                print("Discovered", len(result["snapshot"]["skills"]))
            print(key, result["snapshot"]["digest"][:12], result["alert"])


def studio(r, cli, restart):
    from check_gateway import connect_studio
    from check_studio import run, expect

    owner, eng = setup(r)
    pid = owner["project_id"]
    team(r, pid, "research", "Rhea")
    team(r, pid, "qa", "Quinn")
    configure(r, pid)

    def exercise(page):
        connect_studio(page, cli)
        page.set_viewport_size(dict(width=1440, height=960))
        page.set_default_timeout(13000)
        visit(page, "研發與能力資產")
        panel = page.locator(".panel:not([hidden]) .rd")

        def btn(name):
            return panel.get_by_role("button", name=name, exact=True)

        btn("官方技術庫").click()
        rows = panel.locator(".rdRows button")
        expect(rows).to_have_count(9)
        btn("技能索引 · 56").click()
        expect(rows).to_have_count(3)
        panel.get_by_label("搜尋官方來源").fill("render-docker")
        expect(rows).to_have_count(1)
        expect(panel.locator(".offCandidates details")).to_have_count(1)
        expect(btn("執行研發檢查")).to_have_count(0)
        panel.get_by_label("搜尋官方來源").fill("")
        if folder := os.getenv("ARCH_OFFICIAL_SHOTS"):
            page.screenshot(path=str(Path(folder) / "discovery.png"))
        btn("工作指引").click()
        btn("MCP").click()
        expect(rows).to_have_count(3)
        panel.get_by_label("搜尋官方來源").fill("Cloudflare")
        expect(rows).to_have_count(1)
        expect(panel.locator(".offStatus")).to_contain_text("不註冊遠端 MCP")
        panel.get_by_label("搜尋官方來源").fill("")
        btn("全部").click()
        rows.filter(has_text="Render 部署規劃").click()
        btn("執行研發檢查").click()
        expect(btn("核准並派發")).to_be_enabled()
        expect(panel.locator(".offProof")).to_contain_text("Quinn")
        if folder := os.getenv("ARCH_OFFICIAL_SHOTS"):
            page.screenshot(path=str(Path(folder) / "official.png"))
        for width in [720, 390]:
            page.set_viewport_size(dict(width=width, height=800))
            for sel in (".page", ".panel:not([hidden]) .rd", ".panel:not([hidden]) .rdBody", ".panel:not([hidden]) .rdRows"):
                assert page.locator(sel).evaluate("el=>el.scrollWidth<=el.clientWidth+1"), sel
        btn("核准並派發").click()
        expect(panel.locator(".rdBody")).to_contain_text("Skill · 有效至")
        btn("撤回派發").click()
        btn("確認撤回指引與來源").click()
        expect(btn("執行研發檢查")).to_be_enabled()
        btn("改善任務").click()
        expect(btn("官方技術庫")).to_be_enabled()

    run(exercise)
    print("Studio catalog, search, review, distribution and withdrawal OK")


if __name__ == "__main__":
    if not __debug__ or sys.platform != "linux" or os.getuid() == 0:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch44-") as home:
        check(Path(home), scenario)
    if "--studio" in sys.argv:
        with tempfile.TemporaryDirectory(prefix="arch44-ui-") as home:
            check(Path(home), studio)
