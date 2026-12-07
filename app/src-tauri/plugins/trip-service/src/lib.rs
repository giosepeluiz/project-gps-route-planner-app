//! Notificações, controle de tela/brilho e captura de links compartilhados do Android para a viagem.
//! Com a tela apagada ou o app em segundo plano, o serviço (com a notificação fixa) e um bloqueio de
//! energia parcial mantêm o app vivo para o GPS continuar sendo lido. Fora do Android os comandos não
//! fazem nada.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    plugin::PluginHandle,
    Emitter, Manager,
};

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "de.arqueirover.tripservice";

#[cfg(target_os = "android")]
struct TripService<R: Runtime>(PluginHandle<R>);

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
struct TextArgs {
    title: String,
    text: String,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LeaveAlertArgs {
    title: String,
    text: String,
    yes_label: String,
    no_label: String,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreenModeArgs {
    keep_awake: bool,
    high_brightness: bool,
    brightness: u8,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Granted {
    granted: bool,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct SharedUrlResp {
    url: Option<String>,
}

#[cfg(target_os = "android")]
#[derive(serde::Deserialize)]
struct LeaveDecisionResp {
    yes: Option<bool>,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// Texto curto, sem quebras de linha nem controles, para a notificação (o Android limita o tamanho).
fn clean(text: String, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(target_os = "android")]
fn call<R: Runtime>(
    app: &tauri::AppHandle<R>,
    method: &str,
    title: String,
    text: String,
) -> Result<(), String> {
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>(
            method,
            TextArgs {
                title: clean(title, 80),
                text: clean(text, 200),
            },
        )
        .map_err(|e| e.to_string())
}

/// Liga o serviço e mostra a notificação fixa.
#[tauri::command]
async fn start<R: Runtime>(app: tauri::AppHandle<R>, title: String, text: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    call(&app, "start", title, text)?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, title, text);
    Ok(())
}

/// Troca o texto da notificação fixa (o card da viagem).
#[tauri::command]
async fn update<R: Runtime>(app: tauri::AppHandle<R>, title: String, text: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    call(&app, "update", title, text)?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, title, text);
    Ok(())
}

/// Aviso em destaque (popup): mudança de rota, chegada, próxima parada.
#[tauri::command]
async fn alert<R: Runtime>(app: tauri::AppHandle<R>, title: String, text: String) -> Result<(), String> {
    #[cfg(target_os = "android")]
    call(&app, "alert", title, text)?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, title, text);
    Ok(())
}

/// Notificação interativa com botões para confirmar saída da parada a 1 km.
#[tauri::command]
async fn leave_alert<R: Runtime>(
    app: tauri::AppHandle<R>,
    title: String,
    text: String,
    yes_label: String,
    no_label: String,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>(
            "leaveAlert",
            LeaveAlertArgs {
                title: clean(title, 80),
                text: clean(text, 240),
                yes_label: clean(yes_label, 40),
                no_label: clean(no_label, 40),
            },
        )
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, title, text, yes_label, no_label);
    Ok(())
}

/// Fecha a notificação de saída da parada quando respondida dentro do app.
#[tauri::command]
async fn dismiss_leave_alert<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>("dismissLeaveAlert", ())
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

/// Mantém a tela acesa e/ou com brilho alto na janela atual (só durante a viagem).
#[tauri::command]
async fn set_screen_mode<R: Runtime>(
    app: tauri::AppHandle<R>,
    keep_awake: bool,
    high_brightness: bool,
    brightness: u8,
) -> Result<(), String> {
    #[cfg(target_os = "android")]
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>(
            "setScreenMode",
            ScreenModeArgs {
                keep_awake,
                high_brightness,
                brightness: brightness.clamp(20, 100),
            },
        )
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = (app, keep_awake, high_brightness, brightness);
    Ok(())
}

/// Lê e limpa uma URL recebida por intent (VIEW ou SEND) antes da tela montar.
#[tauri::command]
async fn take_shared_url<R: Runtime>(app: tauri::AppHandle<R>) -> Result<Option<String>, String> {
    #[cfg(target_os = "android")]
    {
        let resp = app
            .state::<TripService<R>>()
            .0
            .run_mobile_plugin::<SharedUrlResp>("takeSharedUrl", ())
            .map_err(|e| e.to_string())?;
        Ok(resp.url)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(None)
    }
}

/// Lê e limpa uma resposta pendente da notificação de saída da parada.
#[tauri::command]
async fn take_leave_decision<R: Runtime>(app: tauri::AppHandle<R>) -> Result<Option<bool>, String> {
    #[cfg(target_os = "android")]
    {
        let resp = app
            .state::<TripService<R>>()
            .0
            .run_mobile_plugin::<LeaveDecisionResp>("takeLeaveDecision", ())
            .map_err(|e| e.to_string())?;
        Ok(resp.yes)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(None)
    }
}

/// Confere se o Android 12+ já autorizou abrir links de rotas.arqueirover.de direto no app.
#[tauri::command]
async fn link_handling_enabled<R: Runtime>(app: tauri::AppHandle<R>) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        let answer = app
            .state::<TripService<R>>()
            .0
            .run_mobile_plugin::<Granted>("linkHandlingEnabled", ())
            .map_err(|e| e.to_string())?;
        Ok(answer.granted)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(true)
    }
}

/// Abre a tela "Abrir por padrão" do Android para ativar links de rotas.arqueirover.de.
#[tauri::command]
async fn open_link_settings<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>("openLinkSettings", ())
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

/// Desliga o serviço e tira a notificação.
#[tauri::command]
async fn stop<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    app.state::<TripService<R>>()
        .0
        .run_mobile_plugin::<()>("stop", ())
        .map_err(|e| e.to_string())?;
    #[cfg(not(target_os = "android"))]
    let _ = app;
    Ok(())
}

/// Android: abre o instalador do sistema para o APK já baixado (e conferido) pelo app.
#[tauri::command]
async fn install_apk<R: Runtime>(app: tauri::AppHandle<R>, path: String) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        #[derive(serde::Serialize)]
        struct PathArgs {
            path: String,
        }
        let answer = app
            .state::<TripService<R>>()
            .0
            .run_mobile_plugin::<Granted>("installApk", PathArgs { path })
            .map_err(|e| e.to_string())?;
        Ok(answer.granted)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, path);
        Err("Só no Android.".into())
    }
}

/// Pede a permissão de notificações (Android 13+). Onde não há o que pedir, vale como dada.
#[tauri::command]
async fn notification_permission<R: Runtime>(app: tauri::AppHandle<R>) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        let answer = app
            .state::<TripService<R>>()
            .0
            .run_mobile_plugin::<Granted>("notificationPermission", ())
            .map_err(|e| e.to_string())?;
        Ok(answer.granted)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, Granted { granted: true });
        Ok(true)
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("trip-service")
        .invoke_handler(tauri::generate_handler![
            start,
            update,
            alert,
            leave_alert,
            dismiss_leave_alert,
            set_screen_mode,
            take_shared_url,
            take_leave_decision,
            link_handling_enabled,
            open_link_settings,
            stop,
            notification_permission,
            install_apk
        ])
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                #[derive(serde::Serialize)]
                #[serde(rename_all = "camelCase")]
                struct EventHandler {
                    handler: Channel,
                }
                #[derive(serde::Deserialize)]
                struct PluginEvent {
                    kind: String,
                    url: Option<String>,
                    yes: Option<bool>,
                }

                let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "TripServicePlugin")?;
                let app_handle = app.clone();
                let _ = handle.run_mobile_plugin::<()>(
                    "setEventHandler",
                    EventHandler {
                        handler: Channel::new(move |event| {
                            if let InvokeResponseBody::Json(payload) = event {
                                if let Ok(ev) = serde_json::from_str::<PluginEvent>(&payload) {
                                    match ev.kind.as_str() {
                                        "sharedUrl" => {
                                            if let Some(u) = ev.url {
                                                let _ = app_handle.emit("deep-link://new-url", vec![u]);
                                            }
                                        }
                                        "leaveDecision" => {
                                            if let Some(yes) = ev.yes {
                                                let _ = app_handle.emit("trip-service://leave-decision", yes);
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Ok(())
                        }),
                    },
                );
                app.manage(TripService(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn texto_da_notificacao_sai_limpo_e_curto() {
        assert_eq!(
            clean("Próxima: Rua A\n\tChegada 09:10".into(), 80),
            "Próxima: Rua AChegada 09:10"
        );
        assert_eq!(clean("x".repeat(500), 200).chars().count(), 200);
        assert_eq!(clean("  ok  ".into(), 80), "ok");
    }
}
