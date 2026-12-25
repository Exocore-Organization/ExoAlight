//! Transient UI requests never enter project files or project history.
use super::*;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Bridge {
    request: Option<(Instant, Value)>,
    report: Option<(Instant, Value)>,
}

static BRIDGE: Mutex<Bridge> = Mutex::new(Bridge {
    request: None,
    report: None,
});

pub(super) fn send(request: Value, project_id: Option<&str>) -> Value {
    let mut envelope =
        json!({"revision":crate::state::unique_id("view"),"project_id":project_id,"view":request});
    if project_id.is_some() {
        envelope["document"] = live::document().into();
    }
    BRIDGE.lock().unwrap().request = Some((Instant::now(), envelope.clone()));
    live::wake();
    envelope
}

pub(super) fn status() -> Value {
    let bridge = BRIDGE.lock().unwrap();
    let describe = |event: &Option<(Instant, Value)>| {
        event.as_ref().map(|(time, v)| {
            let mut v = v.clone();
            v["age_ms"] = json!(time.elapsed().as_millis());
            v
        })
    };
    json!({"requested":describe(&bridge.request),"observed":describe(&bridge.report)})
}

pub(crate) fn poll(report: Value) -> Result<Value, String> {
    if !report.is_object() || report.to_string().len() > 65536 {
        return Err("invalid UI report".into());
    }
    let since = report["sync"].as_str().map(str::to_owned);
    let separate = report["separate_project"] == true && since.is_some();
    let displayed = report["editor"]["project_id"].as_str().map(str::to_owned);
    let document = report["document"].as_str().map(str::to_owned);
    let mut bridge = BRIDGE.lock().unwrap();
    let revision = report["revision"].clone();
    let blocked = report["busy"] == true;
    bridge.report = Some((Instant::now(), report));
    if blocked {
        return Ok(Value::Null);
    }
    let command = bridge
        .request
        .as_ref()
        .filter(|(sent, req)| req["revision"] != revision && sent.elapsed().as_secs() < 30)
        .map(|(_, req)| req.clone());
    drop(bridge);
    let mut update = since.as_deref().map(live::update).unwrap_or(Value::Null);
    if update["patch"]["layer"].is_object()
        && (displayed.as_deref() != update["patch"]["id"].as_str()
            || document.as_deref() != update["patch"]["base"].as_str())
    {
        // Library cards and out-of-date editors have no use for a layer patch.
        update.as_object_mut().unwrap().remove("patch");
    }
    let Some(mut reply) = command else {
        return Ok(update);
    };
    if let Some(id) = reply["project_id"].as_str() {
        let mut tag = live::document();
        let has_project = displayed.as_deref() == Some(id) && document.as_deref() == Some(&tag);
        // Current clients fetch the typed snapshot only when needed. This
        // avoids a second JSON tree containing all embedded image data.
        if !separate || reply["document"] != tag {
            let (p, loaded) = snapshot(active_project)?;
            tag = loaded;
            if p.id != id {
                return Ok(update);
            }
            if !separate && (since.is_none() || !has_project) {
                reply["project"] = serde_json::to_value(p).map_err(|e| e.to_string())?;
            }
        }
        if separate && !has_project {
            reply["load"] = true.into();
        }
        reply["document"] = tag.into();
    }
    if let Value::Object(mut fields) = update {
        if reply.get("project_id").is_some_and(|v| v.is_string()) {
            fields.remove("document");
        }
        reply.as_object_mut().unwrap().extend(fields);
    }
    Ok(reply)
}
