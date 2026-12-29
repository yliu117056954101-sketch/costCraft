//! 账号同步探针：用 WebView2（wry）开一个独立浏览器窗口，打开 ChatGPT / Google 订阅页，
//! 用户在窗口里自己登录（密码/验证码不经过程序），页面文字每 2.5 秒经 IPC 回传，
//! 落盘到 `<data_dir>/web/web-probe.json`（{url,title,text}），用于确认能否读出套餐与续订日期。
//!
//! 用法：costCraft --web-probe [url]（默认 https://chatgpt.com/）

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

/// 注入到每个页面的采集脚本：定时把 location.href / title / body.innerText 投给宿主。
const COLLECT_JS: &str = r#"
(function () {
  function post() {
    try {
      var t = (document.body && document.body.innerText) || '';
      if (t.length > 40000) t = t.slice(0, 40000);
      window.ipc.postMessage(JSON.stringify({ url: location.href, title: document.title, text: t }));
    } catch (e) {}
  }
  setInterval(post, 2500);
  setTimeout(post, 800);
})();
"#;

pub fn run_probe(url: &str) -> Result<(), String> {
    // WebView2 的登录态（cookie/缓存）持久化在 <data_dir>/web，独立于用户日常浏览器
    let dir: PathBuf = crate::model::data_dir().join("web");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建 {} 失败: {}", dir.display(), e))?;
    println!("[web-probe] 用户数据目录: {}", dir.display());
    println!("[web-probe] 打开: {}", url);
    println!("[web-probe] 请在窗口里登录；登录后打开订阅/账单页，页面文字会自动回传。Ctrl+C 或关窗结束。");

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("costCraft · 账号探针（登录后打开订阅页）")
        .with_inner_size(tao::dpi::LogicalSize::new(1180.0, 820.0))
        .build(&event_loop)
        .map_err(|e| format!("创建窗口失败: {}", e))?;

    let out_json = dir.join("web-probe.json");
    let last_sig = Arc::new(Mutex::new(String::new()));
    let last_sig2 = last_sig.clone();
    let out_json2 = out_json.clone();

    let mut context = WebContext::new(Some(dir.clone()));
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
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
    let _webview = builder
        .build(&window)
        .map_err(|e| format!("创建 WebView 失败: {}", e))?;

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
