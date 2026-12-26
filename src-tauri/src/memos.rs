use crate::{config::AppState, model::Settings, usage_stats::{self, UsageResizeDirection, WindowAction}};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, io::Write, path::Path, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, Window};

const LABEL: &str = "memos";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoDraft {
    pub id: String,
    pub title: String,
    pub html: String,
    #[serde(default)]
    pub text: String,
    pub preview: String,
    pub pinned: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memo {
    #[serde(flatten)]
    draft: MemoDraft,
    #[serde(default)]
    pin_order: Option<usize>,
    updated_at: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoSummary {
    id: String,
    title: String,
    preview: String,
    pinned: bool,
    pin_order: Option<usize>,
    updated_at: String,
}

impl From<&Memo> for MemoSummary {
    fn from(memo: &Memo) -> Self {
        Self {
            id: memo.draft.id.clone(),
            title: memo.draft.title.clone(),
            preview: memo.draft.preview.clone(),
            pinned: memo.draft.pinned,
            pin_order: memo.pin_order,
            updated_at: memo.updated_at.clone(),
        }
    }
}

fn normalize_pin_order(memos: &mut [Memo]) {
    let mut pinned: Vec<_> = memos.iter_mut().filter(|memo| memo.draft.pinned).collect();
    pinned.sort_by(|a, b| a.pin_order.unwrap_or(usize::MAX).cmp(&b.pin_order.unwrap_or(usize::MAX))
        .then_with(|| b.updated_at.cmp(&a.updated_at))
        .then_with(|| a.draft.id.cmp(&b.draft.id)));
    for (position, memo) in pinned.into_iter().enumerate() {
        memo.pin_order = Some(position);
    }
}

fn persist_memos(path: &Path, memos: &[Memo]) -> Result<(), String> {
    let parent = path.parent().ok_or("备忘录目录不可用")?;
    fs::create_dir_all(parent).map_err(|_| "无法创建备忘录目录")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|_| "无法创建备忘录存储文件")?;
    serde_json::to_writer(temporary.as_file_mut(), memos).map_err(|_| "无法写入备忘录")?;
    temporary.flush().and_then(|_| temporary.as_file().sync_all()).map_err(|_| "无法写入备忘录")?;
    temporary.persist(path).map_err(|_| "无法保存备忘录")?;
    Ok(())
}

#[derive(Default)]
pub struct MemoStore {
    data: Mutex<Option<Vec<Memo>>>,
    pending_selection: Mutex<Option<String>>,
}

impl MemoStore {
    fn with_memos<T>(&self, path: &Path, action: impl FnOnce(&mut Vec<Memo>) -> Result<T, String>) -> Result<T, String> {
        let mut data = self.data.lock().map_err(|_| "备忘录暂不可用")?;
        if data.is_none() {
            let mut memos: Vec<Memo> = match fs::read(path) {
                Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "备忘录文件无法读取")?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(_) => return Err("无法读取备忘录".into()),
            };
            normalize_pin_order(&mut memos);
            *data = Some(memos);
        }
        action(data.as_mut().ok_or("备忘录暂不可用")?)
    }

    fn save(&self, path: &Path, mut draft: MemoDraft) -> Result<MemoSummary, String> {
        if draft.id.is_empty() || draft.id.len() > 64 || !draft.id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
            return Err("备忘录标识无效".into());
        }
        draft.preview = draft.preview.chars().take(160).collect();
        self.with_memos(path, |memos| {
            let mut next = memos.clone();
            let pin_order = draft.pinned.then(|| {
                memos.iter().find(|memo| memo.draft.id == draft.id && memo.draft.pinned)
                    .and_then(|memo| memo.pin_order)
                    .unwrap_or_else(|| memos.iter().filter(|memo| memo.draft.pinned).filter_map(|memo| memo.pin_order)
                        .max().map_or(0, |last| last + 1))
            });
            let memo = Memo { draft, pin_order, updated_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true) };
            let result = MemoSummary::from(&memo);
            if let Some(existing) = next.iter_mut().find(|item| item.draft.id == memo.draft.id) {
                *existing = memo;
            } else {
                next.push(memo);
            }
            persist_memos(path, &next)?;
            *memos = next;
            Ok(result)
        })
    }

    fn delete(&self, path: &Path, id: &str) -> Result<(), String> {
        self.with_memos(path, |memos| {
            if !memos.iter().any(|memo| memo.draft.id == id) {
                return Ok(());
            }
            let mut next = memos.clone();
            next.retain(|memo| memo.draft.id != id);
            persist_memos(path, &next)?;
            *memos = next;
            Ok(())
        })
    }

    fn reorder(&self, path: &Path, ids: Vec<String>) -> Result<Vec<MemoSummary>, String> {
        self.with_memos(path, |memos| {
            let positions: HashMap<_, _> = ids.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
            let pinned: Vec<_> = memos.iter().filter(|memo| memo.draft.pinned).collect();
            if positions.len() != ids.len() || positions.len() != pinned.len()
                || pinned.iter().any(|memo| !positions.contains_key(memo.draft.id.as_str()))
            {
                return Err("置顶列表已变化，请重新排序".into());
            }

            let mut next = memos.clone();
            for memo in next.iter_mut().filter(|memo| memo.draft.pinned) {
                memo.pin_order = positions.get(memo.draft.id.as_str()).copied();
            }
            persist_memos(path, &next)?;
            let summaries = next.iter().filter(|memo| memo.draft.pinned).map(MemoSummary::from).collect();
            *memos = next;
            Ok(summaries)
        })
    }
}

fn memo_path(state: &AppState) -> std::path::PathBuf {
    state.path.with_file_name("memos.json")
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoAppearance {
    theme: String,
    opacity: u8,
    enabled: bool,
}

impl From<&Settings> for MemoAppearance {
    fn from(settings: &Settings) -> Self {
        Self { theme: settings.theme.clone(), opacity: settings.opacity, enabled: settings.memo_enabled }
    }
}

pub fn notify_settings(app: &AppHandle, settings: &Settings) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = app.emit_to(window.label(), "memos-appearance", MemoAppearance::from(settings));
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoInit {
    appearance: MemoAppearance,
    selected_id: Option<String>,
    summaries: Vec<MemoSummary>,
}

#[tauri::command]
pub fn memo_summaries(state: State<'_, AppState>) -> Result<Vec<MemoSummary>, String> {
    state.memos.with_memos(&memo_path(&state), |memos| Ok(memos.iter().map(MemoSummary::from).collect()))
}

#[tauri::command]
pub fn memo_search(state: State<'_, AppState>, query: String) -> Result<Vec<String>, String> {
    let term = query.trim().to_lowercase();
    state.memos.with_memos(&memo_path(&state), |memos| Ok(memos.iter()
        .filter(|memo| [&memo.draft.title, &memo.draft.text, &memo.draft.preview].iter().any(|value| value.to_lowercase().contains(&term)))
        .map(|memo| memo.draft.id.clone()).collect()))
}

#[tauri::command]
pub fn memo_init(state: State<'_, AppState>) -> Result<MemoInit, String> {
    let appearance = MemoAppearance::from(&state.config.lock().map_err(|_| "配置不可用")?.settings);
    let selected_id = state.memos.pending_selection.lock().map_err(|_| "备忘录暂不可用")?.take();
    let summaries = memo_summaries(state)?;
    Ok(MemoInit { appearance, selected_id, summaries })
}

#[tauri::command]
pub fn memo_read(state: State<'_, AppState>, id: String) -> Result<Memo, String> {
    state.memos.with_memos(&memo_path(&state), |memos| {
        memos.iter().find(|memo| memo.draft.id == id).cloned().ok_or("找不到该备忘录".into())
    })
}

#[tauri::command]
pub async fn memo_save(app: AppHandle, draft: MemoDraft) -> Result<MemoSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let saved = state.memos.save(&memo_path(&state), draft)?;
        let _ = app.emit_to("main", "memo-changed", ());
        Ok(saved)
    }).await.map_err(|_| "备忘录保存任务异常")?
}

#[tauri::command]
pub async fn memo_delete(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.memos.delete(&memo_path(&state), &id)?;
        let _ = app.emit_to("main", "memo-changed", ());
        Ok(())
    }).await.map_err(|_| "备忘录删除任务异常")?
}

#[tauri::command]
pub async fn memo_reorder(app: AppHandle, ids: Vec<String>) -> Result<Vec<MemoSummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let reordered = state.memos.reorder(&memo_path(&state), ids)?;
        let _ = app.emit_to("main", "memo-changed", ());
        Ok(reordered)
    }).await.map_err(|_| "备忘录排序任务异常")?
}

#[tauri::command]
pub async fn memo_open(app: AppHandle, id: Option<String>) -> Result<(), String> {
    if !app.state::<AppState>().config.lock().map_err(|_| "配置不可用")?.settings.memo_enabled {
        return Err("请先在偏好设置中开启备忘录".into());
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = (|| {
            let state = handle.state::<AppState>();
            *state.memos.pending_selection.lock().map_err(|_| "备忘录暂不可用")? = id.clone();
            if let Some(window) = handle.get_webview_window(LABEL) {
                handle.emit_to(LABEL, "memo-select", id).map_err(|_| "无法选择备忘录")?;
                window.unminimize().and_then(|_| window.show()).and_then(|_| window.set_focus())
                    .map_err(|_| "无法打开备忘录窗口")?;
            } else {
                crate::native::main_owned_window(&handle, LABEL, WebviewUrl::App("index.html?view=memos".into()))
                    .and_then(|builder| builder.title("Agent Island · 备忘录")
                        .inner_size(1120.0, 740.0).min_inner_size(620.0, 420.0)
                        .decorations(false).transparent(true).shadow(false).resizable(true).center().build())
                    .map_err(|_| "无法打开备忘录窗口")?;
            }
            Ok(())
        })();
        let _ = send.send(result);
    }).map_err(|_| "无法打开备忘录窗口")?;
    receive.await.map_err(|_| "无法打开备忘录窗口")?
}

#[tauri::command]
pub async fn memo_window_action(window: Window, action: WindowAction, direction: Option<UsageResizeDirection>) -> Result<(), String> {
    if window.label() != LABEL { return Err("此命令仅供备忘录窗口使用".into()); }
    usage_stats::perform_window_action(window, action, direction).await.map_err(|_| "无法操作备忘录窗口".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_round_trips_long_notes_and_preserves_previous_file_on_invalid_data() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("memos.json");
        let store = MemoStore::default();
        let html = "<p>多行正文</p>".repeat(12_000);
        let draft = MemoDraft { id: "memo-1".into(), title: "置顶便笺".into(), html: html.clone(), text: "多行正文".into(), preview: "多行正文".into(), pinned: true };
        store.save(&path, draft.clone()).unwrap();
        store.save(&path, MemoDraft { title: "新标题".into(), ..draft.clone() }).unwrap();
        assert!(store.save(&path, MemoDraft { id: "../outside".into(), ..draft }).is_err());
        MemoStore::default().with_memos(&path, |memos| {
            assert_eq!(memos.len(), 1);
            assert_eq!(memos[0].draft.title, "新标题");
            assert!(memos[0].draft.pinned);
            assert_eq!(memos[0].draft.html, html);
            Ok(())
        }).unwrap();
    }

    #[test]
    fn pin_order_migrates_and_survives_editing_and_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("memos.json");
        fs::write(&path, r#"[
            {"id":"first","title":"旧笔记","html":"","preview":"","pinned":true,"updatedAt":"2026-01-01T00:00:00.000Z"},
            {"id":"second","title":"新笔记","html":"","preview":"","pinned":true,"updatedAt":"2026-01-02T00:00:00.000Z"}
        ]"#).unwrap();
        let store = MemoStore::default();
        let (draft, initial_rank) = store.with_memos(&path, |memos| Ok((memos[1].draft.clone(), memos[1].pin_order))).unwrap();
        assert_eq!(initial_rank, Some(0));
        assert!(store.reorder(&path, vec!["first".into(), "first".into()]).is_err());
        store.reorder(&path, vec!["first".into(), "second".into()]).unwrap();
        store.save(&path, MemoDraft { title: "已编辑".into(), ..draft }).unwrap();
        MemoStore::default().with_memos(&path, |memos| {
            assert_eq!(memos[0].pin_order, Some(0));
            assert_eq!(memos[1].pin_order, Some(1));
            assert_eq!(memos[1].draft.title, "已编辑");
            Ok(())
        }).unwrap();
    }

    #[test]
    fn deleting_a_pinned_memo_persists_remaining_order_and_is_idempotent() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("memos.json");
        let store = MemoStore::default();
        for id in ["first", "second", "third"] {
            store.save(&path, MemoDraft { id: id.into(), title: id.into(), html: String::new(),
                text: String::new(), preview: String::new(), pinned: true }).unwrap();
        }
        store.reorder(&path, vec!["second".into(), "third".into(), "first".into()]).unwrap();
        store.delete(&path, "second").unwrap();
        store.delete(&path, "second").unwrap();
        let appended = store.save(&path, MemoDraft { id: "fourth".into(), title: "第四条".into(), html: String::new(),
            text: String::new(), preview: String::new(), pinned: true }).unwrap();
        assert_eq!(appended.pin_order, Some(3));
        MemoStore::default().with_memos(&path, |memos| {
            assert!(!memos.iter().any(|memo| memo.draft.id == "second"));
            let first = memos.iter().find(|memo| memo.pin_order == Some(0)).unwrap();
            assert_eq!(first.draft.id, "third");
            assert_eq!(memos.len(), 3);
            Ok(())
        }).unwrap();
    }

    #[test]
    fn older_settings_keep_memos_off_by_default() {
        let settings: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert!(!settings.memo_enabled);
    }
}
