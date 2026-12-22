use crate::{app::MotionApp, theme};
use wasm_bindgen::{prelude::*, JsCast};

fn is_devtools_shortcut(event: &eframe::egui::Event) -> bool {
    let eframe::egui::Event::Key { key, modifiers, .. } = event else {
        return false;
    };

    if *key == eframe::egui::Key::F12 {
        return true;
    }

    let chromium_shortcut =
        modifiers.shift && (modifiers.ctrl || modifiers.command || modifiers.mac_cmd);
    let mac_shortcut = modifiers.alt && (modifiers.command || modifiers.mac_cmd);

    (chromium_shortcut || mac_shortcut)
        && matches!(
            key,
            eframe::egui::Key::I | eframe::egui::Key::J | eframe::egui::Key::C
        )
}

pub async fn active_project() -> Result<exoalign_shared::project::Project, String> {
    let response = request("GET", "/api/project", None).await?;
    serde_json::from_str(&response).map_err(|error| format!("Invalid shared project: {error}"))
}

pub async fn list_projects() -> Result<serde_json::Value, String> {
    let response = request("GET", "/api/projects", None).await?;
    serde_json::from_str(&response).map_err(|error| format!("Invalid project list: {error}"))
}

pub async fn create_project(
    args: &serde_json::Value,
) -> Result<exoalign_shared::project::Project, String> {
    let response = request("POST", "/api/projects", Some(args.to_string())).await?;
    serde_json::from_str(&response).map_err(|error| format!("Invalid created project: {error}"))
}

pub async fn open_project(id: &str) -> Result<exoalign_shared::project::Project, String> {
    let response = request(
        "POST",
        "/api/projects/open",
        Some(serde_json::json!({"id":id}).to_string()),
    )
    .await?;
    serde_json::from_str(&response).map_err(|error| format!("Invalid opened project: {error}"))
}

pub async fn import_project(
    project: exoalign_shared::project::Project,
) -> Result<exoalign_shared::project::Project, String> {
    let body = serde_json::to_string(&project).map_err(|error| error.to_string())?;
    let response = request("POST", "/api/projects/import", Some(body)).await?;
    serde_json::from_str(&response).map_err(|error| format!("Invalid imported project: {error}"))
}

pub async fn save_project(project: &exoalign_shared::project::Project) -> Result<(), String> {
    let body = serde_json::to_string(project).map_err(|error| error.to_string())?;
    request("PUT", "/api/project", Some(body)).await.map(|_| ())
}

pub async fn save_project_file(
    file_name: String,
    project: exoalign_shared::project::Project,
) -> Result<(), String> {
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name(&file_name)
        .add_filter("ExoAlight project", &["exoalign"])
        .save_file()
        .await
    else {
        return Err("Project export cancelled".to_owned());
    };
    let bytes = serde_json::to_vec_pretty(&project).map_err(|error| error.to_string())?;
    file.write(&bytes)
        .await
        .map_err(|error| format!("Could not export project: {error}"))
}

async fn request(method: &str, path: &str, body: Option<String>) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = eframe::web_sys::window().ok_or("browser window is unavailable")?;
    let options = eframe::web_sys::RequestInit::new();
    options.set_method(method);
    if let Some(body) = body {
        options.set_body(&JsValue::from_str(&body));
    }
    let request = eframe::web_sys::Request::new_with_str_and_init(path, &options)
        .map_err(|error| format!("could not create request: {error:?}"))?;
    if method != "GET" {
        request
            .headers()
            .set("Content-Type", "application/json")
            .map_err(|error| format!("could not set request headers: {error:?}"))?;
    }
    let response: eframe::web_sys::Response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|error| format!("request failed: {error:?}"))?
        .dyn_into()
        .map_err(|error| format!("invalid HTTP response: {error:?}"))?;
    let text = JsFuture::from(
        response
            .text()
            .map_err(|error| format!("could not read response: {error:?}"))?,
    )
    .await
    .map_err(|error| format!("could not read response body: {error:?}"))?
    .as_string()
    .ok_or("HTTP response body was not text")?;
    if !response.ok() {
        return Err(text);
    }
    Ok(text)
}

#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
    context_menu_passthrough: Closure<dyn FnMut(eframe::web_sys::Event)>,
}

#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        let _ = eframe::WebLogger::init(log::LevelFilter::Info);
        Self {
            runner: eframe::WebRunner::new(),
            context_menu_passthrough: Closure::new(|event: eframe::web_sys::Event| {
                event.stop_immediate_propagation();
            }),
        }
    }

    #[wasm_bindgen]
    pub async fn start(&self, canvas: eframe::web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        canvas.add_event_listener_with_callback_and_bool(
            "contextmenu",
            self.context_menu_passthrough.as_ref().unchecked_ref(),
            true,
        )?;
        let options = eframe::WebOptions {
            renderer: eframe::Renderer::Glow,
            should_stop_propagation: Box::new(|event| !is_devtools_shortcut(event)),
            ..Default::default()
        };
        self.runner
            .start(
                canvas,
                options,
                Box::new(|creation_context| {
                    theme::apply(&creation_context.egui_ctx);
                    Ok(Box::<MotionApp>::default())
                }),
            )
            .await
    }

    #[wasm_bindgen]
    pub fn destroy(&self) {
        self.runner.destroy();
    }
}
