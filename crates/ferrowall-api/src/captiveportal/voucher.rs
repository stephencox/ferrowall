//! `CaptivePortal/Api/VoucherController.php`: the voucher servers, their groups and vouchers,
//! generating, expiring and dropping them, through the port's helper
//! (port/files/ferrowall-vouchers.php: AuthenticationFactory's Voucher provider over the
//! portal's own databases). The controller's checks stay here: the POST, a count from 1 to
//! 10000 with a validity, the group's `&` and `#` dropped. Generated passwords are in the
//! helper's answer only, passed on as the action's answer.

use hyper::Method;
use serde_json::{json, Value};

use super::param;

/// A path argument as the actions use it: `urldecode($provider)`, `urldecode($group)`.
fn decoded(call: &Call, at: usize) -> String {
    crate::mvc::request::urldecode(&param(call, at).unwrap_or_default())
}
use crate::base::api_mutable_model_controller_base::{Failure, ModelController};
use crate::base::search_recordset_base::posted_int;
use crate::mvc::router::{Call, Endpoints};
use crate::AppState;

pub(super) fn routes(api: &mut Endpoints) {
    api.route("captiveportal", "voucher", "list_providers", |call| {
        Box::pin(ModelController::run(call, |state, _| {
            Ok(helper(state, "providers", &json!({}))?.unwrap_or_else(|| json!([])))
        }))
    });
    api.route("captiveportal", "voucher", "list_voucher_groups", |call| {
        let provider = decoded(&call, 0);
        Box::pin(ModelController::run(call, move |state, _| {
            Ok(helper(state, "groups", &json!({"provider": provider}))?
                .unwrap_or_else(|| json!([])))
        }))
    });
    api.route("captiveportal", "voucher", "list_vouchers", |call| {
        let provider = decoded(&call, 0);
        let group = decoded(&call, 1);
        Box::pin(ModelController::run(call, move |state, _| {
            Ok(helper(
                state,
                "vouchers",
                &json!({"provider": provider, "group": group}),
            )?
            .unwrap_or_else(|| json!([])))
        }))
    });
    api.route("captiveportal", "voucher", "drop_voucher_group", |call| {
        let provider = decoded(&call, 0);
        let group = decoded(&call, 1);
        Box::pin(ModelController::run(call, move |state, call| {
            if call.method == Method::POST
                && helper(
                    state,
                    "drop",
                    &json!({"provider": provider, "group": group}),
                )?
                .is_some()
            {
                return Ok(json!({"status": "drop"}));
            }
            Ok(json!({"status": "error"}))
        }))
    });
    api.route(
        "captiveportal",
        "voucher",
        "drop_expired_vouchers",
        |call| {
            let provider = decoded(&call, 0);
            let group = decoded(&call, 1);
            Box::pin(ModelController::run(call, move |state, call| {
                if call.method == Method::POST {
                    if let Some(count) = helper(
                        state,
                        "expired",
                        &json!({"provider": provider, "group": group}),
                    )? {
                        return Ok(json!({"status": "drop", "count": count}));
                    }
                }
                Ok(json!({"status": "error"}))
            }))
        },
    );
    api.route("captiveportal", "voucher", "generate_vouchers", |call| {
        let provider = decoded(&call, 0);
        Box::pin(ModelController::run(call, move |state, call| {
            generate(state, call, &provider)
        }))
    });
    api.route("captiveportal", "voucher", "expire_voucher", |call| {
        let provider = decoded(&call, 0);
        Box::pin(ModelController::run(call, move |state, call| {
            let username = call
                .post
                .get("username")
                .filter(|value| !value.is_null())
                .map(|value| {
                    crate::mvc::response::htmlspecialchars_quotes(&crate::php::string(value))
                });
            if let (true, Some(username)) = (call.method == Method::POST, username) {
                if helper(
                    state,
                    "expire",
                    &json!({"provider": provider, "username": username}),
                )?
                .is_some()
                {
                    return Ok(json!({"status": "ok"}));
                }
            }
            Ok(json!({"status": "error"}))
        }))
    });
}

/// The helper's answer: `Some(result)` when the provider is a voucher server (`result` may
/// be null: expireVoucher() returns nothing), `None` when it isn't.
fn helper(state: &AppState, step: &str, input: &Value) -> Result<Option<Value>, Failure> {
    let answer = ferrowall_model::trust::helper(
        &state.configd,
        state.system.trust_dir(),
        "vouchers",
        step,
        input,
    )?;
    if answer.get("provider") == Some(&json!(true)) {
        Ok(Some(answer.get("result").cloned().unwrap_or(Value::Null)))
    } else {
        Ok(None)
    }
}

/// `generateVouchersAction($provider)`: on a POST, 1 to 10000 vouchers with a validity, in
/// the posted group (striptags, `&` and `#` dropped; `---` without one).
fn generate(state: &AppState, call: &Call, provider: &str) -> Result<Value, Failure> {
    let failed = json!({"status": "error"});
    if call.method != Method::POST {
        return Ok(failed);
    }
    let count = posted_int(&call.post, "count", 0);
    let validity = posted_int(&call.post, "validity", 0);
    let expirytime = posted_int(&call.post, "expirytime", 0);
    let group = match call.post.get("vouchergroup") {
        Some(value) => crate::php::strip_tags(&crate::php::string(value)),
        None => "---".into(),
    }
    .replace(['&', '#'], "");
    if !(count > 0 && count <= 10000 && validity > 0) {
        return Ok(failed);
    }
    let input = json!({
        "provider": provider,
        "group": group,
        "count": count,
        "validity": validity,
        "expirytime": expirytime,
    });
    Ok(helper(state, "generate", &input)?.unwrap_or(failed))
}
