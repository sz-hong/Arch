//! Built-in order contract. No client-supplied SQL, credentials or test results.
use super::super::{
    Failure, Failure::Rejected, Store, acceptance, bundle, deployment, product, sha256, workspace,
};
use super::{
    api::{self, Catalog, Service, User},
    connect,
};
use arch_runtime::product::{Development, Link};
use serde_json::{Value, json};
use tokio_postgres::Transaction;

pub(in crate::postgres) fn order_suite() -> String {
    static SUITE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SUITE
        .get_or_init(|| {
            let source = concat!(
                include_str!("order_checks.rs"),
                include_str!("../../../../../examples/orders/src/api.rs"),
                include_str!("../../../../../examples/orders/src/schema.sql"),
                include_str!("../../../../../examples/orders/src/migration.sql")
            );
            format!("orders-v1-{}", sha256(source.as_bytes()))
        })
        .clone()
}

async fn login(service: &Service, user: User) -> Result<String, api::Error> {
    let code = service.ticket(user).await?;
    let r = service
        .dispatch("POST", "api/login", "", &json!({"code":code}).to_string())
        .await?;
    r["token"]
        .as_str()
        .map(str::to_owned)
        .ok_or(api::Error::Unauthorized)
}

async fn check(service: Service, tests: &mut Vec<Value>) -> Result<(), api::Error> {
    let a = login(&service, User::Customer).await?;
    let b = login(&service, User::Guest).await?;
    let manager = login(&service, User::Manager).await?;
    let menu = service.dispatch("GET", "api/menu", &a, "").await?;
    let item = &menu["menu"][0];
    let id = item["id"].as_str().ok_or(api::Error::Invalid)?;
    let order = json!({"nonce":"qa-order-0001","cart":{(id):2}}).to_string();
    let first = service.dispatch("POST", "api/orders", &a, &order).await?;
    let mut record = |name: &str, passed: bool| {
        tests.push(json!({"name":name,"passed":passed}));
    };
    record(
        "下單與伺服器計價",
        first["id"].is_i64()
            && first["total"] == item["price"].as_i64().ok_or(api::Error::Invalid)? * 2,
    );
    let retry = service.dispatch("POST", "api/orders", &a, &order).await?;
    record("重送不重複", retry == first);
    let second = service.dispatch("POST", "api/orders", &b, &order).await?;
    for (token, expected, name) in [
        (&a, &first, "顧客 A 僅見本人訂單"),
        (&b, &second, "顧客 B 僅見本人訂單"),
    ] {
        let history = service.dispatch("GET", "api/orders", token, "").await?;
        record(
            name,
            first["id"] != second["id"]
                && history["orders"]
                    .as_array()
                    .is_some_and(|rows| rows.len() == 1 && rows[0]["id"] == expected["id"]),
        );
    }
    let change = json!({"id":first["id"],"revision":1,"state":"preparing"}).to_string();
    for (token, name) in [(&a, "顧客不得接單"), (&b, "跨帳號變更遭拒")] {
        record(
            name,
            matches!(
                service.dispatch("POST", "api/status", token, &change).await,
                Err(api::Error::Forbidden)
            ),
        );
    }
    service
        .dispatch("POST", "api/status", &manager, &change)
        .await?;
    let after = service.dispatch("GET", "api/orders", &a, "").await?;
    record(
        "管理員接單後同步狀態",
        after["orders"][0]["state"] == "preparing" && after["orders"][0]["revision"] == 2,
    );
    record(
        "過期版本遭拒",
        matches!(
            service
                .dispatch("POST", "api/status", &manager, &change)
                .await,
            Err(api::Error::Conflict)
        ),
    );
    service.dispatch("POST", "api/logout", &a, "{}").await?;
    record(
        "登出撤銷憑證",
        matches!(
            service.dispatch("GET", "api/orders", &a, "").await,
            Err(api::Error::Unauthorized)
        ),
    );
    Ok(())
}

impl Store {
    async fn run_order_checks(
        &self,
        catalog: Catalog,
        tests: &mut Vec<Value>,
    ) -> Result<Result<(), api::Error>, Failure> {
        let mut db = connect(&self.admin_config()?)
            .await
            .map_err(|_| Failure::Database)?;
        db.batch_execute(
            "SET ROLE arch_order_test; SET search_path=pg_temp;
            SET statement_timeout='1200ms'; SET lock_timeout='500ms'",
        )
        .await?;
        api::migrate(&mut db, "qa")
            .await
            .map_err(|_| Failure::Database)?;
        let isolated: bool = db
            .query_one(
                "SELECT count(*)=3 FROM pg_class WHERE relnamespace=pg_my_temp_schema()
             AND relpersistence='t' AND relname IN ('shop_schema','shop_order','shop_history')",
                &[],
            )
            .await?
            .get(0);
        if !isolated {
            return Err(Failure::Database);
        }
        Ok(check(Service::new(catalog, db, vec![]), tests).await)
    }

    pub(in crate::postgres) async fn check_orders(
        &self,
        tx: &Transaction<'_>,
        d: &Development,
    ) -> Result<Value, Failure> {
        if self.paused() {
            return Err(Rejected("paused"));
        }
        let _slot = self.product_slot.try_lock().map_err(|_| Rejected("busy"))?;
        let p = &d.project_id;
        bundle::current(tx, p, &d.head).await?;
        let (deployment, targets) = deployment::required(tx, p).await?;
        if !acceptance::order_targets(&targets) {
            return Err(Rejected("deployment_postgres"));
        }
        let link = Link {
            plan_id: d.plan_id.clone(),
            revision: d.revision,
        };
        let reworks = product::check_plan(tx, p, Some(&link), false).await?;
        if !acceptance::staffed(tx, p, &d.plan_id).await?
            || tx
                .query_opt(
                    "SELECT FROM work_plan WHERE id=$1 AND project_id=$2 AND deliverable='orders'",
                    &[&d.plan_id, p],
                )
                .await?
                .is_none()
        {
            return Err(Rejected("plan_stale"));
        }
        let repo = workspace::repo(tx, &self.root, p, false).await?;
        if !repo.files(&d.head).await?.iter().any(|f| f == "shop.json") {
            return Err(Rejected("invalid_catalog"));
        }
        let source = repo.read(&d.head, "shop.json").await?;
        let catalog = Catalog::parse(&source).ok_or(Rejected("invalid_catalog"))?;
        let mut tests = Vec::new();
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            self.run_order_checks(catalog, &mut tests),
        )
        .await
        .map_err(|_| Rejected("busy"))??;
        if outcome.is_err() {
            tests.push(json!({"name":"訂單服務執行","passed":false}));
        }
        let passed = tests.len() == 9 && tests.iter().all(|t| t["passed"] == true);
        let report = json!({"project_id":p,"plan_id":d.plan_id,"oid":d.head,"recipe":"orders","suite":order_suite(),
            "deployment":deployment,"sha256":sha256(source.as_bytes()),"tests":tests,"passed":passed,"local":true});
        let result =
            product::save_report(tx, p, &d.head, "orders", Some(&d.plan_id), reworks, report)
                .await?;
        tx.execute(
            "UPDATE work_plan SET revision=revision+1 WHERE id=$1",
            &[&d.plan_id],
        )
        .await?;
        Ok(result)
    }
}
