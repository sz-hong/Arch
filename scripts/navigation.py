"""Move between Studio pages the way the Owner does: section first, then its tab."""
import re

SECTIONS = {
    "專案工作": ("任務規劃", "專案資料夾", "開發工作區", "協作與會議", "員工工作流程"),
    "公司管理": ("公司營運中心", "組織與員工", "監察與決策", "經費與資源", "員工能力與履歷"),
    "研發": ("研發與能力資產", "自主研發"),
    "知識與工具": ("知識與記憶", "工具管理中心"),
    "設定": ("工作區設定", "模型設定"),
}


def visit(page, title):
    section = next(name for name, pages in SECTIONS.items() if title in pages)
    if not page.locator(".sidebar").count():
        page.get_by_title("顯示側欄").click()
    page.locator(".bottom").get_by_text(section, exact=True).click()
    page.locator(".page > header nav").get_by_text(title, exact=True).click()


def leave(page):
    page.get_by_title("返回對話").click()
