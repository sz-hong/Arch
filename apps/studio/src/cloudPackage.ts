import { strToU8, zipSync } from "fflate"

export type Manifest = {
  project_id: string
  deployment: string
  source: string
  targets: Record<string, string>
  steps: { service: string; provider: string; requires: string[] }[]
}

// Generate data only. The ZIP intentionally contains no secrets or executable hooks.
export function downloadPackage(manifest: Manifest) {
  const t = manifest.targets
  const name = "arch-" + manifest.project_id.slice(0, 12) + "-" + t.environment
  const files: Record<string, Uint8Array> = {}
  const add = (key: string, value: object) => {
    files[key] = strToU8(JSON.stringify(value, null, 2) + "\n")
  }
  add("arch-plan.json", manifest)
  const notes = [
    "# 部署交接 · " + name,
    "",
    "本包只含設定草稿，請另備經審查的原始碼及憑證。套用可能收費。正式環境須另行核准。",
    "請將設定放到對應專案，先核對資源名稱、區域、配額、備份、網路、角色及 Git 提交。",
    "不含資料庫內容或遷移。請先備份並驗證還原，使用受管秘密參照。",
    "",
    "## 執行順序",
    ...manifest.steps.map(
      (s, i) => i + 1 + ". " + s.provider + " · " + s.service + "　前置 " + (s.requires.join("、") || "無"),
    ),
    "",
    "## 套用前檢查",
  ]
  if (
    t.backend === "Render Web Service" ||
    t.frontend === "Render Static Site" ||
    t.database === "Render Postgres"
  ) {
    const db = t.database === "Render Postgres"
    const services: object[] = []
    if (t.backend === "Render Web Service") {
      const envVars: object[] = []
      if (t.database !== "none")
        envVars.push(
          db
            ? { key: "DATABASE_URL", fromDatabase: { name: name + "-db", property: "connectionString" } }
            : { key: "DATABASE_URL", sync: false },
        )
      if (t.model !== "none") envVars.push({ key: "MODEL_ENDPOINT", sync: false })
      services.push({
        type: "web",
        name: name + "-api",
        runtime: "docker",
        dockerfilePath: "./backend/Dockerfile",
        dockerContext: "./backend",
        autoDeployTrigger: "off",
        healthCheckPath: "/health",
        envVars,
      })
    }
    if (t.frontend === "Render Static Site")
      services.push({
        type: "web",
        name: name + "-web",
        runtime: "static",
        buildCommand: "true",
        staticPublishPath: "./public",
        autoDeployTrigger: "off",
      })
    const environment = {
      name: t.environment,
      ...(services.length ? { services } : {}),
      ...(db ? { databases: [{ name: name + "-db", ipAllowList: [] }] } : {}),
    }
    add("render.yaml", { projects: [{ name, environments: [environment] }] })
    notes.push(
      "Render Blueprint 使用 YAML 相容的 JSON。若未指定方案，新服務與資料庫可能套用付費預設值。請確認服務和資料庫位於同一區域。提供 backend/Dockerfile、PORT 監聽與 /health。非 Render 資料庫請自行設定 TLS 連線。",
    )
  }
  if (t.frontend === "Cloudflare Pages") add("wrangler.jsonc", { name, pages_build_output_dir: "./public" })
  if (t.frontend === "Vercel")
    add("vercel.json", { framework: null, outputDirectory: "public", buildCommand: "", installCommand: "" })
  if (t.frontend === "Google Cloud Firebase Hosting")
    add("firebase.json", { hosting: { public: "public", ignore: ["**/.*", "**/node_modules/**"] } })
  if (t.frontend === "AWS Amplify")
    add("amplify.yml", {
      version: 1,
      frontend: {
        phases: { build: { commands: ["test -f public/index.html"] } },
        artifacts: { baseDirectory: "public", files: ["**/*"] },
      },
    })
  if (t.backend === "Google Cloud Run") {
    add("cloud-run.json", {
      apiVersion: "serving.knative.dev/v1",
      kind: "Service",
      metadata: { name },
      spec: {
        template: {
          metadata: { annotations: { "autoscaling.knative.dev/maxScale": "3" } },
          spec: { containers: [{ image: "REPLACE_WITH_IMAGE_DIGEST", ports: [{ containerPort: 8080 }] }] },
        },
      },
    })
    notes.push(
      "Cloud Run 請替換映像摘要、綁定最小權限服務帳戶並配置 Cloud SQL 連線、Secret Manager 和最大容量。",
    )
  }
  if (t.backend === "AWS ECS") {
    add("ecs-service.json", {
      AWSTemplateFormatVersion: "2010-09-09",
      Parameters: {
        Cluster: { Type: "String" },
        TaskDefinitionArn: { Type: "String" },
        Subnets: { Type: "List<AWS::EC2::Subnet::Id>" },
        SecurityGroups: { Type: "List<AWS::EC2::SecurityGroup::Id>" },
      },
      Resources: {
        Api: {
          Type: "AWS::ECS::Service",
          Properties: {
            Cluster: { Ref: "Cluster" },
            TaskDefinition: { Ref: "TaskDefinitionArn" },
            LaunchType: "FARGATE",
            DesiredCount: 1,
            NetworkConfiguration: {
              AwsvpcConfiguration: {
                AssignPublicIp: "DISABLED",
                Subnets: { Ref: "Subnets" },
                SecurityGroups: { Ref: "SecurityGroups" },
              },
            },
          },
        },
      },
    })
    notes.push(
      "AWS CloudFormation 需既有 Fargate 叢集、任務定義、私有子網和安全群組。另接 RDS、入口及健康檢查。",
    )
  }
  if (t.mobile === "Expo EAS")
    add("eas.json", {
      build: {
        [t.environment]: {
          distribution: t.environment === "production" ? "store" : "internal",
          environment: t.environment === "staging" ? "preview" : t.environment,
        },
      },
    })
  if (t.model !== "none") notes.push("模型請在後端設定端點與授權，限制請求量，禁止將權杖打包至前端。")
  notes.push(
    "未附設定的服務請使用供應商控制台另外建立。逐層驗證後回填結果。",
    "若失敗，停止下游發布並按相反順序回復應用版本。資料庫復原另行審批。",
  )
  files["README.md"] = strToU8(notes.join("\n") + "\n")
  const url = URL.createObjectURL(new Blob([new Uint8Array(zipSync(files))], { type: "application/zip" }))
  const a = document.createElement("a")
  a.href = url
  a.download = name + "-" + manifest.deployment.slice(0, 8) + ".zip"
  a.click()
  window.setTimeout(() => URL.revokeObjectURL(url), 60000)
}
