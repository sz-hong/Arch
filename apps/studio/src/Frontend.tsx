import { useEffect, useRef, useState } from "react"
import { ArrowLeft, Camera, CodeXml, Monitor, Play, RotateCw, Smartphone, ListChecks } from "lucide-react"
import { call } from "./client"
import type { Change } from "./ProjectBuild"
import "./frontend.css"

type Props = {
  approved?: string
  project_id: string
  head: string
  changes: Change[]
  files: string[]
  paused: boolean
  tests: { name: string; input: string[]; expected: string }[]
  read: (path: string) => Promise<string>
  update: (c: Change) => void
  back: () => void
}
type Part =
  | string
  | { tag: string; className?: string; label?: string; action?: string; disabled: boolean; children: Part[] }
type Screen = { tree: Part[]; css: string; sha256: string }
type Evidence = { name: string; image: string; passed: boolean; reason: string }
const safe = new Set(
  "div p span main article aside header footer section nav button ul ol li h1 h2 h3 h4 strong b small em i code pre output br hr time dl dt dd table thead tbody tr th td".split(
    " ",
  ),
)
const frameHTML =
  "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\"><style></style><body></body>"
function paint(doc: Document, screen: Screen, press: (action: string) => void) {
  function create(part: Part): Node {
    if (typeof part === "string") return doc.createTextNode(part)
    if (!safe.has(part.tag)) throw Error("frontend_tree")
    const element = doc.createElement(part.tag)
    if (part.className) element.className = part.className
    if (part.label) element.setAttribute("aria-label", part.label)
    if (part.tag === "button") {
      const button = element as HTMLButtonElement
      button.type = "button"
      button.disabled = part.disabled
      const action = part.action
      if (action) {
        button.dataset.action = action
        button.addEventListener("click", () => press(action))
      }
    }
    element.append(...part.children.map(create))
    return element
  }
  doc.querySelector("style")!.textContent = screen.css
  doc.body.replaceChildren(...screen.tree.map(create))
}
// Render a bounded, script-free viewport snapshot. Never serialize the host UI.
async function capture(doc: Document) {
  const width = doc.documentElement.clientWidth,
    height = doc.documentElement.clientHeight
  if (!width || !height || width > 3000 || height > 2000) throw Error("capture")
  const markup = new XMLSerializer().serializeToString(doc.documentElement)
  const image = new Image()
  image.src =
    "data:image/svg+xml;charset=utf-8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" width="' +
        width +
        '" height="' +
        height +
        '"><foreignObject width="100%" height="100%">' +
        markup +
        "</foreignObject></svg>",
    )
  await image.decode()
  const canvas = document.createElement("canvas")
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext("2d")!
  ctx.fillStyle = "#fff"
  ctx.fillRect(0, 0, width, height)
  ctx.drawImage(image, 0, 0)
  return canvas.toDataURL("image/png")
}
const messages: Record<string, string> = {
  export_path: "匯出檔名須使用 src 下的英文模組簡名，且大小寫不得重複。",
  workspace_stale: "版本已變更，請返回專案重新整理。",
  busy: "執行名額使用中，請重試。",
  frontend_style: "請移除外部樣式、網址或不支援的 CSS。",
  frontend_unavailable: "找不到 Vite 執行環境，請核對 ARCH_FRONTEND_RUNTIME。",
  invalid_manifest: "請核對元件路徑、測試動作與 npm 版本。",
  paused: "公司已暫停。",
  capture: "無法擷取此畫面。",
  limit: "已達 32 步，請重設畫面。",
  preview_failed: "無法顯示此畫面，請重設或返回專案測試以檢查入口與元件。",
}
function message(e: unknown) {
  return (
    messages[e instanceof Error ? e.message : String(e)] ?? "無法載入預覽，請返回專案確認版本和執行環境。"
  )
}
export default function Frontend(p: Props) {
  const [mode, tab] = useState<"qa" | "code">("qa")
  const [phone, narrow] = useState(false)
  const [ready, load] = useState(false)
  const [file, select] = useState(p.files[0])
  const [original, remember] = useState<{ path: string; content: string }>()
  const [error, fail] = useState("")
  const [shots, save] = useState<Evidence[]>([])
  const [packing, pack] = useState(false)
  const [pending, busy] = useState(false)
  const [testing, test] = useState(false)
  const [step, progress] = useState("")
  const [actions, move] = useState<string[]>([])
  const [revision, identify] = useState("")
  const frame = useRef<HTMLIFrameElement>(null)
  const seq = useRef(0)
  const draft = p.changes.find((c) => c.path === file)
  const body = draft?.content ?? (original?.path === file ? original.content : undefined)
  const lock = packing || testing || pending || !revision || p.paused
  useEffect(() => {
    if (mode !== "code" || draft || body !== undefined) return
    let live = true
    p.read(file)
      .then((content) => {
        if (live) remember({ path: file, content })
      })
      .catch(() => {
        if (live) fail("無法讀取檔案。")
      })
    return () => {
      live = false
    }
  }, [mode, file, p.head, body])
  async function render(path: string[], id: number, onPress?: (a: string) => void) {
    const screen = await call<Screen>("frontend.preview", {
      build: { project_id: p.project_id, head: p.head, changes: p.changes },
      actions: path,
    })
    if (id !== seq.current || !frame.current) throw Error("stale")
    const doc = frame.current.contentDocument!
    paint(
      doc,
      screen,
      onPress ??
        ((key) => {
          if (id !== seq.current) return
          if (path.length >= 32) {
            fail(messages.limit)
            return
          }
          void refresh([...path, key])
        }),
    )
    identify(screen.sha256.slice(0, 8))
    move(path)
    return doc
  }
  async function refresh(path: string[]) {
    const id = ++seq.current
    busy(true)
    fail("")
    try {
      await render(path, id)
    } catch (e) {
      if (id === seq.current) {
        fail(message(e))
        identify("")
      }
    } finally {
      if (id === seq.current) busy(false)
    }
  }
  useEffect(() => {
    const id = ++seq.current
    save([])
    identify("")
    test(false)
    progress("")
    frame.current?.contentDocument?.body?.replaceChildren()
    if (!ready || p.paused) {
      busy(false)
      return
    }
    busy(true)
    const timer = setTimeout(() => {
      if (id === seq.current) void refresh([])
    }, 350)
    return () => {
      clearTimeout(timer)
      seq.current++
    }
  }, [ready, p.project_id, p.head, p.changes, p.paused])
  async function check() {
    if (lock) return
    const id = ++seq.current
    test(true)
    save([])
    fail("")
    try {
      for (const item of p.tests) {
        progress(item.name)
        const path: string[] = []
        let clicked = ""
        const click = (key: string) => {
          clicked = key
        }
        let doc = await render(path, id, click)
        for (const action of item.input) {
          const target = Array.from(doc.querySelectorAll("button")).find((b) => b.dataset.action === action)
          if (!target || target.disabled || !target.getClientRects().length) throw Error("preview_failed")
          clicked = ""
          target.click()
          if (clicked !== action) throw Error("preview_failed")
          path.push(action)
          doc = await render([...path], id, click)
        }
        const found = doc.body.innerText.includes(item.expected)
        const fits = doc.documentElement.scrollWidth <= doc.documentElement.clientWidth + 1
        const image = await capture(doc)
        if (seq.current !== id) return
        save((old) => [
          ...old,
          {
            name: item.name,
            passed: found && fits,
            reason: !found ? "預期文字未顯示" : !fits ? "水平溢出" : "文字與寬度通過",
            image,
          },
        ])
      }
    } catch (e) {
      if (seq.current === id) fail(message(e))
    } finally {
      if (seq.current === id) {
        test(false)
        progress("")
        const errorId = ++seq.current
        busy(true)
        try {
          await render([], errorId)
        } catch (e) {
          if (seq.current === errorId) fail(message(e))
        } finally {
          if (seq.current === errorId) busy(false)
        }
      }
    }
  }
  async function take() {
    const id = seq.current
    try {
      const image = await capture(frame.current!.contentDocument!)
      if (seq.current === id) {
        tab("qa")
        save((old) => [...old, { name: "手動截圖", image, reason: "待人工複核", passed: true }].slice(-16))
      }
    } catch {
      fail(messages.capture)
    }
  }
  async function download() {
    if (!p.approved || lock) return
    pack(true)
    try {
      const { viteExport } = await import("./viteExport")
      await viteExport(p.project_id, p.head, p.approved, p.read)
    } catch (e) {
      fail(message(e))
    } finally {
      pack(false)
    }
  }
  function resize(value: boolean) {
    if (value !== phone) {
      narrow(value)
      save([])
    }
  }
  return (
    <div className="fe">
      <header>
        <button disabled={packing} onClick={p.back}>
          <ArrowLeft />
          返回專案
        </button>
        <b>前端工作台</b>
        <span>
          {p.changes.length ? "未提交草稿" : "Owner 版本"} · {revision || "—"}
        </span>
        {p.approved && (
          <button
            disabled={lock}
            onClick={() => void download()}
            title="僅匯出已通過的原始碼。離開 Arch 後無隔離保護。"
          >
            {packing ? "準備中…" : "匯出 Vite ZIP"}
          </button>
        )}
        <button title="桌面寬度" disabled={testing} aria-pressed={!phone} onClick={() => resize(false)}>
          <Monitor />
        </button>
        <button title="手機寬度" disabled={testing} aria-pressed={phone} onClick={() => resize(true)}>
          <Smartphone />
        </button>
        <button title="重設畫面" disabled={testing || p.paused || pending} onClick={() => void refresh([])}>
          <RotateCw />
        </button>
        <button disabled={lock} onClick={() => void take()}>
          <Camera />
          截圖
        </button>
      </header>
      <div className="feGrid">
        <div className="feStage">
          <iframe
            sandbox="allow-same-origin"
            title="React 互動預覽"
            srcDoc={frameHTML}
            onLoad={() => load(true)}
            className={phone ? "narrow" : ""}
            inert={lock}
            ref={frame}
          />
          <div role="status" className="feBar" data-error={!!error}>
            {p.paused
              ? "已暫停"
              : error ||
                (step && "QA · " + step) ||
                (pending && "正在更新…") ||
                "已同步 · " + actions.length + " 步"}
            <span>React · Vite · TSX</span>
          </div>
        </div>
        <aside>
          <div className="feTabs">
            <button disabled={testing} aria-pressed={mode === "qa"} onClick={() => tab("qa")}>
              <ListChecks />
              瀏覽器驗收
            </button>
            <button disabled={testing} aria-pressed={mode === "code"} onClick={() => tab("code")}>
              <CodeXml />
              即時編輯
            </button>
          </div>
          {mode === "code" ? (
            <>
              <select aria-label="編輯元件" value={file} onChange={(e) => select(e.target.value)}>
                {p.files.map((f) => (
                  <option key={f}>{f}</option>
                ))}
              </select>
              <textarea
                aria-label="前端原始碼"
                spellCheck={false}
                value={body ?? ""}
                disabled={packing || body === undefined || !!draft?.remove}
                onChange={(e) => {
                  const change = draft ?? { path: file, original: body! }
                  p.update({ ...change, content: e.target.value.replace(/\r\n?/g, "\n") })
                }}
              />
              <small>停筆後自動重建草稿並重設互動。返回專案檢查差異後再提交。</small>
            </>
          ) : (
            <>
              <button className="primary" disabled={lock} onClick={() => void check()}>
                <Play />
                {testing ? "檢查中…" : "執行 " + p.tests.length + " 個案例"}
              </button>
              <small>自動點擊按鈕，核對畫面文字及水平溢出。截圖只保留在本次預覽，請人工複核。</small>
              {shots.length === 0 &&
                p.tests.map((t) => (
                  <div className="feCase" key={t.name}>
                    <b>{t.name}</b>
                    <small>{t.input.length} 步</small>
                  </div>
                ))}
              {shots.map((s, i) => (
                <a
                  key={i}
                  className="feShot"
                  href={s.image}
                  download={"arch-" + revision + "-" + (i + 1) + ".png"}
                  data-ok={s.passed}
                >
                  <img src={s.image} alt={s.name} />
                  <div>
                    <b>{s.name}</b>
                    <small>{s.reason} · PNG ↓</small>
                  </div>
                </a>
              ))}
            </>
          )}
        </aside>
      </div>
    </div>
  )
}
