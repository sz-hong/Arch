import { useEffect, useState } from "react"
import type { Scope } from "@arch/protocol"
import { Activity, Cpu, Database, RefreshCw, ShieldCheck } from "lucide-react"
import { call } from "./client"

interface Coverage {
  state: string
  total: number
  indexed: number
  missing: number
  model_hash: string | null
  worker?: {
    state: string
    profiles: string[]
    idle_seconds: number
    rss_kib: number | null
    peak_kib: number | null
  }
}
const models: Record<string, string> = {
  "618a1b659bb020ec1b3606a6a6ba7cd87ac8b60eb79ff966cf32f6731dab1828": "BGE-M3 · INT8",
  e25149de261fc22db9ad96bf3ae1654e2cf62eee41f1cee9442bcd7a66035e62: "BGE-M3 · FP16",
}
const labels: Record<string, string> = {
  unconfigured: "未設定本機模型",
  vector_unavailable: "向量資料庫不可用",
  disabled: "已停用",
  busy: "暫停或資源不足",
  pending: "有待補建的向量",
  current: "索引已齊全",
  stopped: "未執行",
  stopping: "正在退出",
  starting: "載入模型中",
  computing: "運算中",
  idle: "閒置",
  failed: "啟動或推理失敗",
}
const modelName = (hash: string) => models[hash] ?? "本機模型 · " + hash.slice(0, 10)
const mib = (n?: number | null) => (n == null ? "—" : (n / 1024).toFixed(1) + " MiB")
type Action = (method: string, params: object) => Promise<boolean>

function Options({ value, busy, apply }: { value: Coverage; busy: boolean; apply: Action }) {
  const w = value.worker!
  const current = value.model_hash ?? "off"
  const [model, set] = useState(current)
  const [seconds, idle] = useState(String(w.idle_seconds))
  const [ok, confirm] = useState(false)
  const changed = model !== current || Number(seconds) !== w.idle_seconds
  return (
    <form
      onSubmit={async (e) => {
        e.preventDefault()
        if (
          ok &&
          changed &&
          (await apply("memory.configure", {
            model_hash: model,
            idle_seconds: Number(seconds),
            confirm_company: true,
          }))
        )
          confirm(false)
      }}
    >
      <fieldset disabled={busy}>
        <h3>
          <Cpu />
          公司向量模型
        </h3>
        <label>
          Embedding 模型
          <select
            value={model}
            onChange={(e) => {
              set(e.target.value)
              confirm(false)
            }}
          >
            <option value="off">停用語意搜尋</option>
            {w.profiles.map((h) => (
              <option key={h} value={h}>
                {modelName(h)}
              </option>
            ))}
          </select>
        </label>
        {model !== "off" && (
          <code>
            {model.slice(0, 32)}
            <wbr />
            {model.slice(32)}
          </code>
        )}
        <label>
          閒置退出秒數
          <input
            type="number"
            required
            value={seconds}
            min={1}
            max={600}
            onChange={(e) => {
              idle(e.target.value)
              confirm(false)
            }}
          />
        </label>
        <p>
          套用會停止目前的 Worker。切換模型後需補建新指紋的向量，原索引仍會保留。Core 重啟後恢復啟動設定。
        </p>
        <label className="mcCheck">
          <input type="checkbox" required checked={ok} onChange={(e) => confirm(e.target.checked)} />
          確認變更全公司設定
        </label>
        <button className="primary" disabled={!ok || !changed}>
          套用設定
        </button>
      </fieldset>
    </form>
  )
}

export function MemoryIndex({ scope, employee }: { scope: Scope; employee: boolean }) {
  const [value, show] = useState<Coverage>()
  const [busy, lock] = useState(false)
  const [message, notice] = useState("")
  const [failed, fail] = useState(false)
  const [rev, refresh] = useState(0)
  const { project_id, session_id } = scope
  useEffect(() => {
    if (busy) return
    let active = true,
      timer: number
    async function get() {
      try {
        const next = await call<Coverage>("memory.index_status", { project_id, session_id })
        if (active) {
          show(next)
          fail(false)
        }
      } catch {
        if (active) {
          fail(true)
          show(undefined)
        }
      }
      if (active) timer = window.setTimeout(get, 2500)
    }
    void get()
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [project_id, session_id, busy, rev])
  const act: Action = async (method, params) => {
    lock(true)
    notice("")
    try {
      const res = await call<{ queued?: boolean }>(method, { ...scope, ...params })
      notice(
        method === "memory.configure"
          ? "已套用公司設定。"
          : res.queued
            ? "已送出補建請求，請以索引進度確認完成。"
            : "沒有待補建的項目。",
      )
      return true
    } catch (e) {
      notice(
        e instanceof Error && e.message === "busy"
          ? "請確認公司已恢復執行且有可用資源。"
          : "設定或索引已變更，請核對後再試。",
      )
      return false
    } finally {
      lock(false)
    }
  }
  const worker = value?.worker
  return (
    <div className="mcIndex">
      <div className="mcRow">
        <span role="status">
          {failed ? "無法讀取，正在重試…" : message || "每 2.5 秒更新，查看進度不會啟動模型。"}
        </span>
        <button className="mcPush" onClick={() => refresh((n) => n + 1)}>
          <RefreshCw />
          更新
        </button>
      </div>
      {value && (
        <div className="mcStats">
          <div>
            <section>
              <h3>
                <Database />
                可見記憶索引
              </h3>
              <div className="mcRow">
                <strong>
                  {value.indexed} / {value.total} 筆
                </strong>
                <span className="mcPush">{labels[value.state]}</span>
              </div>
              <progress value={value.indexed} max={value.total || 1} aria-label="向量索引進度" />
              <p>限目前對話可讀的有效記憶，尚有 {value.missing} 筆未建立向量。</p>
              <button
                className="primary"
                disabled={
                  busy ||
                  value.state !== "pending" ||
                  !value.model_hash ||
                  worker?.state === "computing" ||
                  worker?.state === "starting"
                }
                onClick={() => act("memory.reindex", { model_hash: value.model_hash })}
              >
                補建缺少的向量
              </button>
            </section>
            <section>
              <h3>
                <Activity />
                本機 Worker
              </h3>
              <dl>
                <dt>執行狀態</dt>
                <dd>{worker ? labels[worker.state] : "不可用"}</dd>
                <dt>目前常駐記憶體</dt>
                <dd>{mib(worker?.rss_kib)}</dd>
                <dt>本次尖峰</dt>
                <dd>{mib(worker?.peak_kib)}</dd>
              </dl>
              <small>程序退出或無法量測時，記憶體用量顯示為「—」。</small>
            </section>
          </div>
          {employee ? (
            <p>如需變更公司向量模型，請從總經理對話開啟知識與記憶。</p>
          ) : worker ? (
            <Options
              key={value.model_hash + ":" + worker.idle_seconds}
              value={value}
              apply={act}
              busy={busy}
            />
          ) : (
            <section>
              <h3>
                <Cpu />
                公司向量模型
              </h3>
              <p>
                {value.state === "vector_unavailable"
                  ? "請檢查 PostgreSQL 的 pgvector 擴充套件及向量表維度。"
                  : "尚無可用設定，仍可查詢文字和證據圖譜。"}
              </p>
              <p>
                在 Linux x86_64 主機使用安裝工具驗證 BGE-M3，將模型目錄、指紋與 Python 設定交給
                Core，再重新啟動。
              </p>
              <code>python3 scripts/bge_m3.py --help</code>
              <p>詳見 docs/v0.3.0/BGE-M3.md</p>
            </section>
          )}
        </div>
      )}
      <div className="mcFoot">
        <ShieldCheck />
        僅能選用 Core 已設定的本機模型。資料不會送往外部 Embedding 服務。
      </div>
    </div>
  )
}
