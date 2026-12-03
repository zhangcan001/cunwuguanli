use super::*;
use serde::Deserialize;

const PDF_LIMIT: usize = 16 * 1024 * 1024;

#[cfg(windows)]
fn native_pdf(window: tauri::WebviewWindow, paper: Option<String>) -> Result<Vec<u8>> {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Environment6, ICoreWebView2_16, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
        },
        PrintToPdfStreamCompletedHandler,
    };
    use windows::core::Interface;
    let (width, height) = match paper.as_deref() {
        None | Some("A4") => (210.0, 297.0),
        Some("A5") => (148.0, 210.0),
        Some("Letter") => (215.9, 279.4),
        _ => return Err("纸张规格无效。".into()),
    };
    let (result, receive) = std::sync::mpsc::sync_channel(1);
    window
        .with_webview(move |webview| {
            // Tauri invokes this closure on the owning WebView thread.
            let completion = result.clone();
            let launch = || -> windows::core::Result<()> {
                let engine = unsafe { webview.controller().CoreWebView2()? };
                let engine = engine.cast::<ICoreWebView2_16>()?;
                let environment = webview.environment().cast::<ICoreWebView2Environment6>()?;
                let settings = unsafe { environment.CreatePrintSettings()? };
                unsafe {
                    settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)?;
                    settings.SetPageWidth(width / 25.4)?;
                    settings.SetPageHeight(height / 25.4)?;
                    settings.SetMarginTop(0.0)?;
                    settings.SetMarginBottom(0.0)?;
                    settings.SetMarginLeft(0.0)?;
                    settings.SetMarginRight(0.0)?;
                    settings.SetShouldPrintHeaderAndFooter(false)?;
                    settings.SetShouldPrintBackgrounds(true)?;
                }
                let callback =
                    PrintToPdfStreamCompletedHandler::create(Box::new(move |status, stream| {
                        let output = (|| -> Result<Vec<u8>> {
                            status.map_err(|_| "WebView 无法生成 PDF。")?;
                            let stream = stream.ok_or("WebView 未返回 PDF 数据。")?;
                            let mut data = Vec::new();
                            let mut buf = [0u8; 32 * 1024];
                            loop {
                                let mut count = 0u32;
                                unsafe {
                                    stream
                                        .Read(
                                            buf.as_mut_ptr().cast(),
                                            buf.len() as u32,
                                            Some(&mut count),
                                        )
                                        .ok()
                                }
                                .map_err(|_| "无法读取生成的 PDF。")?;
                                if count == 0 {
                                    break;
                                }
                                if count as usize > buf.len()
                                    || data.len() + count as usize > PDF_LIMIT
                                {
                                    return Err("PDF 超出 16 MiB 限额。".into());
                                }
                                data.extend_from_slice(&buf[..count as usize]);
                            }
                            if !data.starts_with(b"%PDF-") {
                                return Err("生成的文件不是有效 PDF。".into());
                            }
                            Ok(data)
                        })();
                        let _ = completion.send(output);
                        Ok(())
                    }));
                unsafe { engine.PrintToPdfStream(&settings, &callback) }
            };
            if launch().is_err() {
                let _ = result.send(Err(
                    "当前 WebView 无法在内存中生成 PDF，请检查 WebView2 版本。".into(),
                ));
            }
        })
        .map_err(|_| "无法打开应用的打印服务。")?;
    receive
        .recv_timeout(std::time::Duration::from_secs(30))
        .map_err(|_| "PDF 生成未完成，请再次预览后重试。")?
}

#[tauri::command]
pub(crate) async fn office_pdf(
    window: tauri::WebviewWindow,
    paper: Option<String>,
) -> Result<String> {
    #[cfg(windows)]
    {
        blocking(move || native_pdf(window, paper).map(|data| encode(&data))).await
    }
    #[cfg(not(windows))]
    {
        let _ = (window, paper);
        Err("当前平台无法生成 PDF。".into())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Job {
    id: String,
    title: String,
    source: String,
    status: String,
    requested_at: String,
    paper: Option<String>,
}

#[tauri::command]
pub(crate) fn office_print_jobs(
    state: tauri::State<'_, DatabaseState>,
    offset: u32,
) -> Result<Vec<Job>> {
    access(&state, |_, conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id,title,source_type,status,requested_at,paper_code FROM print_jobs
            ORDER BY requested_at DESC,rowid DESC LIMIT 25 OFFSET ?1",
            )
            .map_err(error)?;
        let rows = stmt
            .query_map([offset], |r| {
                Ok(Job {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    source: r.get(2)?,
                    status: r.get(3)?,
                    requested_at: r.get(4)?,
                    paper: r.get(5)?,
                })
            })
            .map_err(error)?;
        rows.collect::<rusqlite::Result<_>>().map_err(error)
    })
}

#[derive(Deserialize)]
pub(crate) struct PrintRequest {
    title: String,
    source: String,
    attachment: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Preferences {
    paper: String,
    printer: String,
}

fn preferences(conn: &Connection, fixed: bool) -> Result<Preferences> {
    let settings = crate::system::configuration::settings(conn)?;
    Ok(Preferences {
        paper: if fixed { "A4".into() } else { settings.paper },
        printer: settings.printer,
    })
}

#[tauri::command]
pub(crate) fn office_print_preferences(
    state: tauri::State<'_, DatabaseState>,
    fixed: bool,
) -> Result<Preferences> {
    access(&state, |_, conn| preferences(conn, fixed))
}

#[tauri::command]
pub(crate) fn office_print_start(
    state: tauri::State<'_, DatabaseState>,
    request: PrintRequest,
) -> Result<String> {
    let title = bounded(&request.title, 180, true)?;
    if !matches!(
        request.source.as_str(),
        "document" | "report" | "ledger" | "meeting" | "voters" | "receipt" | "public"
    ) {
        return Err("打印材料类型无效。".into());
    }
    access(&state, |_, conn| {
        if let Some(key) = &request.attachment {
            uuid(key)?;
            let found=conn.query_row("SELECT EXISTS(SELECT 1 FROM generated_document_outputs o JOIN attachments a ON a.id=o.attachment_id
                WHERE o.attachment_id=?1 AND a.deleted_at IS NULL)",[key],|r|r.get::<_,bool>(0)).map_err(error)?;
            if !found {
                return Err("打印附件不存在。".into());
            }
        }
        let key = id();
        let defaults = preferences(conn, request.source == "document")?;
        conn.execute("INSERT INTO print_jobs(id,source_attachment_id,title,source_type,paper_code,printer_name) VALUES(?1,?2,?3,?4,?5,NULLIF(?6,''))",
            params![key,request.attachment,title,request.source,defaults.paper,defaults.printer]).map_err(error)?;
        Ok(key)
    })
}

#[tauri::command]
pub(crate) fn office_print_finish(
    state: tauri::State<'_, DatabaseState>,
    key: String,
    submitted: bool,
) -> Result<()> {
    uuid(&key)?;
    let (status, result) = if submitted {
        ("submitted", "dialog_requested")
    } else {
        ("failed", "dialog_unavailable")
    };
    access(&state, |_, conn| {
        let tx = conn.unchecked_transaction().map_err(error)?;
        let affected=tx.execute(&format!("UPDATE print_jobs SET status=?2,result_code=?3,finished_at=max(requested_at,{NOW})
            WHERE id=?1 AND status='queued'"),params![key,status,result]).map_err(error)?;
        if affected != 1 {
            return Err("打印任务状态已变动。".into());
        }
        if submitted {
            audit(&tx, "print", "request", "print_jobs", Some(&key))?;
        } else {
            crate::system::audit(
                &tx,
                "print",
                "request",
                "failure",
                Some("dialog_unavailable"),
            )?;
        }
        tx.commit().map_err(error)
    })
}
