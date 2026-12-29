//! 账号同步探针：用 WebView2（wry）开一个独立浏览器窗口，打开 ChatGPT / Google / WorkBuddy 订阅页，
//! 用户在窗口里自己登录（密码/验证码不经过程序），页面文字每 2.5 秒经 IPC 回传，
//! 落盘到 `<web 候选目录>/web-probe.json`（{url,title,text}），用于确认能否读出套餐与续订日期。
//!
//! WebView2 登录态目录候选与 `sync` 共用 `model::web_profile_candidates()`：
//! 设了 `COSTCRAFT_DATA_DIR` → `<data_dir>/web`；否则 `%LOCALAPPDATA%\costCraft\web` → `<exe目录>\costCraft-data\web`，
//! 按序选第一个能 build 的（Roaming 下 WebView2 会报 0x800700AA，不用）。
//!
//! 用法：costCraft --web-probe [url]（默认 https://chatgpt.com/）

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

/// 注入到每个页面的采集脚本：定时把 location.href / title / body.innerText / 页面链接投给宿主；
/// 同时把 target=_blank 与 window.open 改成本窗口跳转（探针窗口无标签页，否则“个人中心”这类新开链接点击无反应）。
const COLLECT_JS: &str = r#"
(function () {
  try {
    window.open = function (u) { if (u) location.href = String(u); return null; };
    document.addEventListener('click', function (ev) {
      var a = ev.target && ev.target.closest ? ev.target.closest('a[href]') : null;
      if (a && (a.target === '_blank' || a.target === 'blank')) {
        ev.preventDefault();
        if (a.href) location.href = a.href;
      }
    }, true);
  } catch (e) {}
  function post() {
    try {
      var t = (document.body && document.body.innerText) || '';
      if (t.length > 40000) t = t.slice(0, 40000);
      var links = [];
      var as = document.querySelectorAll('a[href]');
      for (var i = 0; i < as.length && i < 120; i++) {
        var txt = (as[i].innerText || '').trim().slice(0, 40).replace(/\s+/g, ' ');
        if (txt) links.push(txt + ' => ' + as[i].href);
      }
      window.ipc.postMessage(JSON.stringify({ url: location.href, title: document.title, text: t, links: links }));
    } catch (e) {}
  }
  setInterval(post, 2500);
  setTimeout(post, 800);
})();
"#;

pub fn run_probe(url: &str) -> Result<(), String> {
    println!("[web-probe] 打开: {}", url);
    println!("[web-probe] 请在窗口里登录；登录后打开订阅/账单页，页面文字会自动回传。Ctrl+C 或关窗结束。");

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("costCraft · 账号探针（登录后打开订阅页）")
        .with_inner_size(tao::dpi::LogicalSize::new(1180.0, 820.0))
        .build(&event_loop)
        .map_err(|e| format!("创建窗口失败: {}", e))?;

    // WebView2 登录态（cookie/缓存）持久化在候选目录，独立于用户日常浏览器；按候选顺序选第一个能 build 的
    let candidates = crate::model::web_profile_candidates();
    let last_sig = Arc::new(Mutex::new(String::new()));
    // 建成的 WebContext 需与 WebView 同生命周期（事件循环不返回，留在本栈帧）
    let mut contexts: Vec<WebContext> = Vec::new();
    let mut built: Option<wry::WebView> = None;
    let mut active_dir: Option<PathBuf> = None;
    let mut last_err = String::from("没有可用的 WebView2 数据目录候选");
    for dir in &candidates {
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!(
                "[web-probe] 候选 {} 创建 WebView 失败: {}，换下一个",
                dir.display(),
                e
            );
            last_err = e.to_string();
            continue;
        }
        contexts.push(WebContext::new(Some(dir.clone())));
        let ctx = contexts.last_mut().expect("just pushed");
        let last_sig2 = last_sig.clone();
        let out_json2 = dir.join("web-probe.json");
        let mut builder = WebViewBuilder::new_with_web_context(ctx)
            .with_url(url)
            .with_initialization_script(COLLECT_JS)
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let body = req.body();
                let _ = std::fs::write(&out_json2, body);
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(body) {
                    let u = v.get("url").and_then(|x| x.as_str()).unwrap_or("");
                    let title = v.get("title").and_then(|x| x.as_str()).unwrap_or("");
                    let t = v.get("text").and_then(|x| x.as_str()).unwrap_or("");
                    let sig = format!("{}|{}", u, t.chars().count());
                    let mut prev = last_sig2.lock().unwrap();
                    if *prev != sig {
                        *prev = sig;
                        println!(
                            "[web-probe] url={} title={:?} text_chars={}",
                            u,
                            title,
                            t.chars().count()
                        );
                    }
                }
            });
        #[cfg(target_os = "windows")]
        {
            use wry::WebViewBuilderExtWindows;
            // 本机 WebView2 渲染进程沙箱起不来（只有 browser/gpu/utility，无 renderer 子进程，窗口白屏，
            // 与艾特阅读白屏同一症状）；实测 --no-sandbox 后正常加载渲染。
            builder = builder.with_additional_browser_args("--no-sandbox");
        }
        match builder.build(&window) {
            Ok(w) => {
                built = Some(w);
                active_dir = Some(dir.clone());
                break;
            }
            Err(e) => {
                eprintln!(
                    "[web-probe] 候选 {} 创建 WebView 失败: {}，换下一个",
                    dir.display(),
                    e
                );
                last_err = e.to_string();
            }
        }
    }
    let Some(active_dir) = active_dir else {
        let _ = built;
        return Err(format!("创建 WebView 失败: {}", last_err));
    };
    println!("[web-probe] 用户数据目录: {}", active_dir.display());
    let _webview = built;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
