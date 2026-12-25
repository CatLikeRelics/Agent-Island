use crate::{
    balance_history::{BalanceChange, DailyBalanceChange},
    codex_usage::{self, DailyTokens, LocalUsage, Tokens},
    config::AppState,
    model::{Balance, Period, UsageFontSettings},
    quota_refresh::{self, Refresh},
};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder, Window};
use tauri_runtime::ResizeDirection;

const LABEL: &str = "usage-stats";
const WINDOW_ACTION_ERROR: &str = "无法操作模型调用统计窗口";

#[tauri::command]
pub async fn usage_stats_open(app: tauri::AppHandle) -> Result<(), String> {
    let (send, receive) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    // Serialize lookup and creation on the event loop, including concurrent
    // clicks. The async command avoids blocking Windows' IPC/UI thread.
    app.run_on_main_thread(move || {
        let result = (|| {
            if let Some(window) = handle.get_webview_window(LABEL) {
                window.unminimize()?;
                window.show()?;
                return window.set_focus();
            }
            WebviewWindowBuilder::new(&handle, LABEL, WebviewUrl::App("index.html?view=usage-stats".into()))
                .title("Agent Island · 模型调用统计")
                .inner_size(940.0, 690.0)
                .min_inner_size(520.0, 400.0)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(true)
                .visible(true)
                .focused(true)
                .center()
                .build()?;
            Ok(())
        })();
        let _ = send.send(result.map_err(|_| "无法打开模型调用统计窗口".to_string()));
    }).map_err(|_| "无法打开模型调用统计窗口")?;
    receive.await.map_err(|_| "无法打开模型调用统计窗口")?
}

#[derive(Serialize)]
pub struct UsageStatsAppearance {
    theme: String,
    fonts: UsageFontSettings,
}

fn require_stats_window(label: &str) -> Result<(), String> {
    if label == LABEL { Ok(()) } else { Err("此命令仅供模型调用统计窗口使用".into()) }
}

#[tauri::command]
pub fn usage_stats_appearance(window: Window, state: State<'_, AppState>) -> Result<UsageStatsAppearance, String> {
    require_stats_window(window.label())?;
    let config = state.config.lock().map_err(|_| "配置不可用")?;
    Ok(UsageStatsAppearance { theme: config.settings.theme.clone(), fonts: config.settings.display.usage })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Drag,
    Resize,
    Close,
    Minimize,
    ToggleMaximize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageResizeDirection {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

impl From<UsageResizeDirection> for ResizeDirection {
    fn from(direction: UsageResizeDirection) -> Self {
        match direction {
            UsageResizeDirection::North => Self::North,
            UsageResizeDirection::South => Self::South,
            UsageResizeDirection::East => Self::East,
            UsageResizeDirection::West => Self::West,
            UsageResizeDirection::NorthEast => Self::NorthEast,
            UsageResizeDirection::NorthWest => Self::NorthWest,
            UsageResizeDirection::SouthEast => Self::SouthEast,
            UsageResizeDirection::SouthWest => Self::SouthWest,
        }
    }
}

async fn start_window_drag(window: Window, direction: Option<ResizeDirection>) -> Result<(), String> {
    #[cfg(windows)]
    {
        let (send, receive) = tokio::sync::oneshot::channel();
        let target = window.clone();
        window.run_on_main_thread(move || {
            let _ = send.send(windows_drag::post(&target, direction));
        }).map_err(|_| WINDOW_ACTION_ERROR)?;
        receive.await.map_err(|_| WINDOW_ACTION_ERROR)?
    }
    #[cfg(not(windows))]
    {
        let result = match direction {
            None => window.start_dragging(),
            Some(direction) => window.start_resize_dragging(direction),
        };
        result.map_err(|_| WINDOW_ACTION_ERROR.into())
    }
}

#[tauri::command]
pub async fn usage_stats_window_action(window: Window, action: WindowAction, direction: Option<UsageResizeDirection>) -> Result<(), String> {
    require_stats_window(window.label())?;
    perform_window_action(window, action, direction).await
}

pub(crate) async fn perform_window_action(window: Window, action: WindowAction, direction: Option<UsageResizeDirection>) -> Result<(), String> {
    let result = match action {
        WindowAction::Drag => return start_window_drag(window, None).await,
        WindowAction::Resize => {
            let direction = direction.ok_or("请指定窗口缩放方向")?;
            return start_window_drag(window, Some(direction.into())).await;
        }
        WindowAction::Close => window.close(),
        WindowAction::Minimize => window.minimize(),
        WindowAction::ToggleMaximize => window.is_maximized().and_then(|maximized| {
            if maximized { window.unmaximize() } else { window.maximize() }
        }),
    };
    result.map_err(|_| WINDOW_ACTION_ERROR.into())
}

#[cfg(windows)]
mod windows_drag {
    use super::{ResizeDirection, Window, WINDOW_ACTION_ERROR};
    use windows_sys::Win32::{
        Foundation::{LPARAM, POINT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture},
            WindowsAndMessaging::{
                GetCursorPos, IsChild, PostMessageW, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
                HTCAPTION, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, WM_NCLBUTTONDOWN,
            },
        },
    };

    fn parameters(cursor: POINT, direction: Option<ResizeDirection>) -> Option<(WPARAM, LPARAM)> {
        // Win32 MAKELPARAM packs two signed 16-bit screen coordinates by value.
        let x = i16::try_from(cursor.x).ok()? as u16;
        let y = i16::try_from(cursor.y).ok()? as u16;
        let packed = u32::from(x) | (u32::from(y) << 16);
        let hit = match direction {
            None => HTCAPTION,
            Some(ResizeDirection::North) => HTTOP,
            Some(ResizeDirection::South) => HTBOTTOM,
            Some(ResizeDirection::East) => HTRIGHT,
            Some(ResizeDirection::West) => HTLEFT,
            Some(ResizeDirection::NorthEast) => HTTOPRIGHT,
            Some(ResizeDirection::NorthWest) => HTTOPLEFT,
            Some(ResizeDirection::SouthEast) => HTBOTTOMRIGHT,
            Some(ResizeDirection::SouthWest) => HTBOTTOMLEFT,
        };
        Some((hit as WPARAM, packed as LPARAM))
    }

    pub(super) fn post(window: &Window, direction: Option<ResizeDirection>) -> Result<(), String> {
        let hwnd = window.hwnd().map_err(|_| WINDOW_ACTION_ERROR)?.0;
        let mut cursor = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut cursor) } == 0 {
            return Err(WINDOW_ACTION_ERROR.into());
        }
        let (hit, packed) = parameters(cursor, direction).ok_or("鼠标坐标超出 Windows 原生拖动范围")?;

        // The webview can capture the press. Release only this window's capture
        // (including its child windows) on the owning UI thread.
        let capture = unsafe { GetCapture() };
        if !capture.is_null() {
            if capture != hwnd && unsafe { IsChild(hwnd, capture) } == 0 {
                return Err("另一窗口正在捕获鼠标".into());
            }
            if unsafe { ReleaseCapture() } == 0 {
                return Err(WINDOW_ACTION_ERROR.into());
            }
        }

        // Tao 0.37.2 posts a POINTS pointer here. Post the packed value and
        // return before Windows enters its modal move/size loop.
        if unsafe { PostMessageW(hwnd, WM_NCLBUTTONDOWN, hit, packed) } == 0 {
            return Err(WINDOW_ACTION_ERROR.into());
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn caption_packs_signed_screen_coordinates_without_truncation() {
            let (hit, packed) = parameters(POINT { x: -363, y: -32 }, None).unwrap();
            assert_eq!(hit, HTCAPTION as WPARAM);
            assert_eq!(packed, 0xffe0_fe95u32 as LPARAM);
            assert_eq!(parameters(POINT { x: -32_768, y: 32_767 }, None).unwrap().1, 0x7fff_8000u32 as LPARAM);
            assert_eq!(parameters(POINT { x: 32_767, y: -32_768 }, None).unwrap().1, 0x8000_7fffu32 as LPARAM);
            assert!(parameters(POINT { x: -32_769, y: 0 }, None).is_none());
            assert!(parameters(POINT { x: 0, y: 32_768 }, None).is_none());
        }

        #[test]
        fn all_eight_resize_directions_use_the_native_hit_test_and_same_point() {
            for (direction, expected) in [
                (ResizeDirection::North, HTTOP), (ResizeDirection::South, HTBOTTOM),
                (ResizeDirection::East, HTRIGHT), (ResizeDirection::West, HTLEFT),
                (ResizeDirection::NorthEast, HTTOPRIGHT), (ResizeDirection::NorthWest, HTTOPLEFT),
                (ResizeDirection::SouthEast, HTBOTTOMRIGHT), (ResizeDirection::SouthWest, HTBOTTOMLEFT),
            ] {
                assert_eq!(parameters(POINT { x: -363, y: 20 }, Some(direction)),
                    Some((expected as WPARAM, 0x0014_fe95u32 as LPARAM)));
            }
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CodexStats {
    tokens: Option<Tokens>,
    periods: Vec<Period>,
    daily: Vec<DailyTokens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    coverage_note: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeepSeekStats {
    balances: Vec<Balance>,
    changes: Vec<BalanceChange>,
    daily: Vec<DailyBalanceChange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Serialize)]
pub struct UsageStats {
    codex: CodexStats,
    deepseek: DeepSeekStats,
}

fn usage_stats(local: LocalUsage, result: Refresh) -> UsageStats {
    let periods: Vec<_> = result.codex.periods.into_iter().filter(|period| period.remaining_percent.is_some()).collect();
    let codex_error = local.error.or_else(|| local.tokens.is_none().then_some(result.codex.error).flatten());
    UsageStats {
        codex: CodexStats {
            tokens: local.tokens, periods, daily: local.daily, error: codex_error,
            coverage_note: local.coverage_note,
        },
        deepseek: DeepSeekStats {
            balances: result.deepseek.balances.into_iter().filter(|balance| balance.balance.is_some()).collect(),
            changes: result.changes, daily: result.daily, observed_at: result.observed_at, error: result.deepseek.error,
        },
    }
}

#[tauri::command]
pub async fn usage_stats_read(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<UsageStats, String> {
    let config = state.config.lock().map_err(|_| "配置不可用")?.clone();
    let local = tauri::async_runtime::spawn_blocking(move || codex_usage::read(&config));
    let result = quota_refresh::refresh(&app, &state).await?;
    let local = local.await.unwrap_or_else(|_| LocalUsage {
        error: Some("无法读取 Codex 本地 Token 统计".into()),
        ..LocalUsage::default()
    });
    Ok(usage_stats(local, result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Snapshot, quota::normalize_codex};
    use serde_json::json;

    #[test]
    fn no_tokens_falls_back_to_periods_and_reports_independent_provider_errors() {
        let codex = normalize_codex(&json!({"primary":{"used_percent":25}}), "2026-11-29T09:00:00Z".into()).unwrap();
        let mut deepseek = Snapshot::empty("deepseek");
        deepseek.error = Some("missing key".into());
        let stats = usage_stats(LocalUsage::default(), Refresh { codex, deepseek, changes: vec![], daily: vec![], observed_at: None });
        let json = serde_json::to_value(stats).unwrap();
        assert!(json["codex"]["tokens"].is_null());
        assert_eq!(json["codex"]["periods"][0]["remainingPercent"], 75.0);
        assert_eq!(json["deepseek"]["error"], "missing key");
        assert_eq!(json["deepseek"]["balances"], json!([]));
        assert_eq!(json["codex"]["daily"], json!([]));
        assert_eq!(json["deepseek"]["daily"], json!([]));
        assert!(json["deepseek"].get("observedAt").is_none());
    }

    #[test]
    fn statistics_commands_are_scoped_to_the_statistics_window() {
        let main: serde_json::Value = serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let stats: serde_json::Value = serde_json::from_str(include_str!("../capabilities/usage-stats.json")).unwrap();
        assert_eq!(stats["windows"], json!(["usage-stats"]));
        assert_eq!(stats["permissions"], json!(["usage-stats-read", "usage-stats-appearance", "usage-stats-window-action"]));
        assert!(main["permissions"].as_array().unwrap().iter().all(|permission| !stats["permissions"].as_array().unwrap().contains(permission)));
        assert!(require_stats_window("main").is_err());
        assert!(require_stats_window("usage-stats").is_ok());
    }

    #[test]
    fn window_action_args_use_camel_case_and_all_eight_native_directions() {
        for (wire, direction) in [
            ("north", ResizeDirection::North), ("south", ResizeDirection::South),
            ("east", ResizeDirection::East), ("west", ResizeDirection::West),
            ("northEast", ResizeDirection::NorthEast), ("northWest", ResizeDirection::NorthWest),
            ("southEast", ResizeDirection::SouthEast), ("southWest", ResizeDirection::SouthWest),
        ] {
            let parsed: UsageResizeDirection = serde_json::from_value(json!(wire)).unwrap();
            assert_eq!(ResizeDirection::from(parsed), direction);
        }
        assert!(matches!(serde_json::from_value(json!("toggleMaximize")), Ok(WindowAction::ToggleMaximize)));
        assert!(serde_json::from_value::<UsageResizeDirection>(json!("NorthEast")).is_err());
        assert!(serde_json::from_value::<WindowAction>(json!("settings_save")).is_err());
        let appearance = UsageStatsAppearance { theme: "dark".into(), fonts: UsageFontSettings::default() };
        assert_eq!(serde_json::to_value(appearance).unwrap(),
            json!({"theme":"dark","fonts":{"scale":100,"titleSize":16,"bodySize":13,"metaSize":11}}));
    }
}
