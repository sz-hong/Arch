"""Serve jobs to an external agent over MCP. The employee decides its tools and Skills."""
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile

import psycopg

from check_local import sample, settled, snapshot
from check_storage import CORE, check
from check_workspace import team
from navigation import visit

SKILL = "---\nname: house-style\ndescription: 公司的程式慣例\nversion: {}\n---\n{}"


class Agent:
    """A plain MCP client, started the way Codex and Claude Code start one."""

    def __init__(self, home, access):
        env = dict(os.environ, HOME=str(home), XDG_DATA_HOME=str(home / "data"))
        self.child = subprocess.Popen([CORE, "--agent-serve", access], env=env, text=True,
                                      stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.count = 0
        hello = self.send("initialize", protocolVersion="2025-06-18", capabilities={},
                          clientInfo=dict(name="test", version="1"))
        assert "task_get" in hello["instructions"] and hello["serverInfo"]["name"] == "arch"
        self.write(dict(jsonrpc="2.0", method="notifications/initialized"))

    def write(self, message):
        print(json.dumps(message), file=self.child.stdin, flush=True)

    def send(self, method, **params):
        self.count += 1
        self.write(dict(jsonrpc="2.0", id=self.count, method=method, params=params))
        assert select.select([self.child.stdout], [], [], 10)[0], "MCP timeout"
        reply = json.loads(self.child.stdout.readline())
        assert reply["id"] == self.count
        return reply["result"]

    def tools(self):
        return {t["name"] for t in self.send("tools/list")["tools"]}

    def call(self, tool, error=None, /, **arguments):
        result = self.send("tools/call", name=tool, arguments=arguments)
        text = result["content"][0]["text"]
        assert result["isError"] == bool(error), text
        if error:
            assert text.startswith(error + ":"), text
            return text
        return json.loads(text)

    def close(self):
        self.child.stdin.close()
        assert self.child.wait(timeout=10) == 0


def access(home, workspace):
    """The launcher reads this inside Core. It is never sent to Studio."""
    key = (home / "data/Arch/database.key").read_text()
    with psycopg.connect(host=str(home / ".arch-ipc"), port=5432, dbname="postgres", user="arch_admin",
                         password=key) as db:
        return db.execute("SELECT access_id FROM local_job WHERE workspace_id=%s", (workspace,)).fetchone()[0]


def office(request, folder):
    """An engineer, a tester and a connected project."""
    project, lead, engineer = team(request)
    revision = request("rev", "org.snapshot")["revision"]
    tester = request("qa", "org.change", revision=revision, plan=dict(
        action="establish", template="qa", name="Noa",
        placement=dict(project_id=project, profile_id=profile(request, lead))))["session_id"]
    request("link", "local.link", project_id=project, path=str(folder))
    return project, engineer, tester


def profile(request, session):
    jobs = request("profile", "org.snapshot")["assignments"]
    return next(a["profile_id"] for a in jobs if a["session_id"] == session)


def backend(home):
    def scenario(request, cli, restart):
        shop = sample(home / "shop")
        before = snapshot(shop)
        project, engineer, tester = office(request, shop)
        make, verify = (request(k, "local.open", project_id=project, title=k)["workspace_id"]
                        for k in ("訂單頁", "測試訂單頁"))
        settled(request, project)

        # Skills and tools belong to the role.
        old, new = (request(f"skill{v}", "skill.install", markdown=SKILL.format(v, body))["skill_id"]
                    for v, body in (("1.0.0", "舊"), ("1.1.0", "金額一律用整數")))
        for i, skill in enumerate((old, new)):
            request(f"attach{i}", "role.attach", role="engineering", skill_id=skill)
        request("none", "role.attach", "organization_denied", role="owner", skill_id=new)
        request("gone", "role.detach", "not_found", role="engineering", skill_id=old)
        roles = {r["role"]: r for r in request("roles", "role.list")["items"]}
        assert [s["name"] for s in roles["engineering"]["skills"]] == ["arch-engineering", "house-style"]
        assert [s["name"] for s in roles["qa"]["skills"]] == ["arch-qa"]

        job = dict(project_id=project, workspace_id=make, session_id=engineer, goal="新增訂單頁面",
                   acceptance="可以送出訂單", needs=[], reworks=1)
        for i, (change, code) in enumerate((
            (dict(goal=" "), "invalid_request"), (dict(reworks=6), "invalid_request"),
            (dict(goal="api_key=sk-abcdefghijklmnop"), "sensitive_input"),
            (dict(needs=[verify]), "needs_pending"), (dict(session_id=make), "assignment_expired"),
            (dict(workspace_id=engineer), "local_busy"),
        )):
            request(f"bad{i}", "local.assign", code, **job | change)
        request("job", "local.assign", **job)
        request("again", "local.assign", "local_assigned", **job)
        key = access(home, make)
        log = request("log", "local.log", project_id=project, workspace_id=make)
        assert log["job"]["role"] == "engineering" and key not in json.dumps(log)
        assert cli("--agent-serve", make, input="").returncode != 0

        # Work, ask, and receive the answer.
        agent = Agent(home, key)
        assert "history_search" in agent.tools() and "cost_quote" not in agent.tools()
        agent.call("cost_quote", "agent_denied")
        agent.call("task_report", "invalid_request", text="a", project_id=project)
        agent.call("task_report", "sensitive_input", text="Authorization: Bearer abcdefghijkl")
        task = agent.call("task_get")
        assert (task["goal"], task["attempt"], task["reworks_left"]) == ("新增訂單頁面", 1, 1), task
        assert task["returned_because"] is None
        assert agent.call("skill_read", name="house-style")["body"] == "金額一律用整數"
        agent.call("skill_read", "skill_denied", name="arch-qa")
        assert agent.call("task_report", text="頁面完成")["messages"] == []
        agent.call("task_ask", text="要支援外送嗎？")
        assert request("log", "local.log", project_id=project, workspace_id=make)["job"]["state"] == "waiting"
        request("tell", "local.tell", project_id=project, workspace_id=make, text="先不用")
        finish = dict(summary="新增訂單頁", tests="npm test 通過", risks="無")
        held = agent.call("task_submit", **finish)
        assert not held["submitted"] and held["messages"] == ["先不用"]

        # A proposal becomes memory only after approval, and only for the department.
        agent.call("memory_propose", text="結帳金額曾因浮點數出錯")
        assert not agent.call("memory_search", query="浮點數")["items"]
        finding = next(n for n in request("log", "local.log", project_id=project, workspace_id=make)["notes"]
                       if n["kind"] == "finding")
        request("keep", "local.remember", project_id=project, note_id=finding["id"])
        request("keep2", "local.remember", "not_found", project_id=project, note_id=finding["id"])
        assert agent.call("memory_search", query="浮點數")["items"][0]["text"] == "結帳金額曾因浮點數出錯"

        # Access ends with the submission. A return opens the next attempt.
        request("early", "local.return", "local_unsubmitted", project_id=project, workspace_id=make, text="x")
        assert agent.call("task_submit", **finish) == dict(submitted=True)
        agent.call("task_get", "agent_denied")
        assert agent.tools() == set()
        request("return", "local.return", project_id=project, workspace_id=make, text="數量可以輸入負數")
        agent.call("task_get", "agent_denied")
        agent.close()
        restart()
        agent = Agent(home, access(home, make))
        task = agent.call("task_get")
        assert (task["returned_because"], task["attempt"]) == ("數量可以輸入負數", 2)
        assert agent.call("history_search", query="負數")["items"][0]["kind"] == "return"
        agent.call("task_submit", **finish | dict(summary="修正數量檢查"))
        request("limit", "local.return", "rework_limit", project_id=project, workspace_id=make, text="再改")
        agent.close()

        # The tester receives the result, different tools and no department memory.
        request("check", "local.assign", **job | dict(workspace_id=verify, session_id=tester, needs=[make]))
        agent = Agent(home, access(home, verify))
        task = agent.call("task_get")
        assert task["previous_work"][0]["result"]["summary"] == "修正數量檢查"
        assert [s["name"] for s in task["skills"]] == ["arch-qa"]
        assert not agent.call("memory_search", query="浮點數")["items"]
        request("pause", "system.pause", reason="test")
        agent.call("task_get", "paused")
        request("resume", "system.resume", reason="test")
        agent.call("task_get")
        revision = request("rev", "org.snapshot")["revision"]
        request("release", "org.change", revision=revision, plan=dict(action="release", session_id=tester))
        agent.call("task_get", "agent_denied")
        agent.close()
        assert snapshot(shop) == before

    check(home, scenario)


def studio(home):
    def scenario(request, cli, restart):
        from check_gateway import connect_studio
        from check_studio import expect, run

        project, engineer, _ = office(request, sample(home / "shop"))
        work = request("open", "local.open", project_id=project, title="新增訂單頁面")["workspace_id"]
        settled(request, project)
        request("skill", "skill.install", markdown=SKILL.format("1.0.0", "金額一律用整數"))

        def exercise(page):
            connect_studio(page, cli)
            page.reload()

            def shot(name):
                if folder := os.getenv("ARCH_SHOTS"):
                    page.screenshot(path=str(Path(folder) / f"agents-{name}.png"))

            visit(page, "組織與員工")
            page.get_by_role("button", name="職位工具與 Skill").click()
            role = page.get_by_role("region", name="軟體工程師")
            expect(role).to_contain_text("history_search")
            role.get_by_label("加入 Skill").select_option(label="house-style v1.0.0")
            role.get_by_role("button", name="加入").click()
            expect(role.get_by_role("button", name="移除 house-style")).to_be_visible()
            expect(page.get_by_role("region", name="測試工程師")).not_to_contain_text("移除")
            shot("roles")

            visit(page, "專案資料夾")
            card = page.get_by_role("article", name="新增訂單頁面")
            card.get_by_role("button", name="交辦工作").click()
            card.get_by_label("負責員工").select_option(engineer)
            card.get_by_label("工作目標").fill("新增訂單頁面，客人可以選擇餐點與數量")
            card.get_by_label("驗收條件").fill("數量只能是 1 到 99 的整數")
            shot("assign")
            card.get_by_role("button", name="確認交辦").click()
            expect(card).to_contain_text("等待開始")

            agent = Agent(home, access(home, work))
            agent.call("task_get")
            agent.call("task_report", text="訂單頁面完成，接著補測試。")
            agent.call("task_ask", text="要支援外送嗎？")
            expect(card).to_contain_text("等待你的回覆")
            expect(card).to_contain_text("要支援外送嗎？")
            card.get_by_label("給員工的訊息").fill("先不用")
            card.get_by_role("button", name="送出").click()
            expect(card).to_contain_text("等待開始")
            agent.call("task_get")
            agent.call("memory_propose", text="結帳金額曾因浮點數出錯")
            agent.call("task_submit", summary="新增訂單頁", tests="npm test 通過", risks="無")
            expect(card).to_contain_text("已交付")
            expect(card).to_contain_text("npm test 通過")
            card.get_by_role("button", name="加入部門記憶").click()
            expect(card).to_contain_text("已加入部門記憶")
            shot("submitted")
            card.get_by_label("退回理由").fill("數量可以輸入負數")
            card.get_by_role("button", name="退回修改").click()
            expect(card).to_contain_text("第 2 次")
            agent.close()
            page.set_viewport_size(dict(width=680, height=640))
            assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")

        run(exercise)

    check(home, scenario)


if __name__ == "__main__":
    if sys.platform != "linux" or os.getuid() == 0 or not __debug__:
        raise SystemExit("Use non-root Linux with assertions")
    with tempfile.TemporaryDirectory(prefix="arch-agents-") as root:
        (studio if "--studio" in sys.argv else backend)(Path(root).resolve())
    print("Role tools for external agents OK")
