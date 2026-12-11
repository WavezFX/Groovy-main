//! Baseline: the same capsule chat as the native spikes, in a transparent
//! WebView2 (wry + tao, the app's versions). Escape writes the typed text to
//! SPIKE_STATS and exits. Not a candidate: the number to beat.
#![windows_subsystem = "windows"]

use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

include!("../../common/content.rs");

fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '<' => o.push_str("\\u003c"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn page() -> String {
    let list: Vec<String> = messages().iter().map(|(m, t)| format!("[{m},{}]", js(t))).collect();
    format!(r#"<!doctype html><meta charset=utf-8><style>
html,body{{margin:0;background:transparent;font:13px "Segoe UI",sans-serif;color:#fff;overflow:hidden;height:100%}}
.cap{{background:rgba(18,18,24,.86);border:1px solid rgba(255,255,255,.12);border-radius:16px;corner-shape:superellipse(1.5)}}
#top{{position:absolute;left:140px;top:12px;width:160px;height:34px;display:flex;align-items:center;justify-content:center;border-radius:17px}}
#log{{position:absolute;left:12px;right:12px;top:58px;bottom:70px;overflow-y:auto;display:flex;flex-direction:column;gap:8px;scrollbar-width:none}}
.b{{max-width:276px;padding:8px 12px;white-space:pre-wrap}} .me{{align-self:flex-end;background:#818CF8;border:0}} .him{{align-self:flex-start}}
pre{{margin:0;padding:12px;font:12px "Cascadia Mono",monospace;background:rgba(8,8,13,.92);border-radius:12px}}
#bar{{position:absolute;left:12px;right:12px;bottom:12px;height:48px;border-radius:24px;display:flex;align-items:center;padding:0 8px 0 18px}}
#in{{flex:1;background:none;border:0;outline:0;color:#fff;font:inherit;font-size:14px}}
#send{{background:#818CF8;color:#fff;border:0;border-radius:16px;height:32px;width:68px;font:inherit}}
</style><div id=top class=cap>Groovy · Night</div><div id=log></div>
<div id=bar class=cap><input id=in placeholder="Message Groovy…" autofocus><button id=send>Send</button></div>
<script>
const M=[{}], CODE={}, AFTER={}; const log=document.getElementById('log'), inp=document.getElementById('in'); let typed='';
function add(me,t){{const d=document.createElement('div');d.className='cap b '+(me?'me':'him');d.textContent=t;if(/[֐-ࣿ]/.test(t))d.dir='rtl';log.append(d);}}
M.forEach(([me,t],i)=>{{add(me,t);if(i===AFTER){{const p=document.createElement('pre');p.className='cap';p.textContent=CODE;log.append(p);}}}});
log.scrollTop=log.scrollHeight;
function send(){{if(!inp.value)return;typed+=inp.value;add(true,inp.value);window.ipc.postMessage('s'+typed);inp.value='';log.scrollTop=log.scrollHeight;}}
document.getElementById('send').onclick=send;
addEventListener('keydown',e=>{{if(e.key==='Enter')send();if(e.key==='Escape')window.ipc.postMessage('q'+typed+inp.value);}});
</script>"#, list.join(","), js(CODE), CODE_AFTER)
}

fn main() -> wry::Result<()> {
    let event_loop = EventLoop::new();
    #[cfg(windows)]
    use tao::platform::windows::WindowBuilderExtWindows;
    let builder = WindowBuilder::new()
        .with_title("Groovy spike")
        .with_inner_size(tao::dpi::LogicalSize::new(440.0, 600.0))
        .with_position(tao::dpi::LogicalPosition::new(200.0, 120.0))
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false);
    #[cfg(windows)]
    let builder = builder.with_skip_taskbar(true);
    let window = builder.build(&event_loop).unwrap();
    let _webview = WebViewBuilder::new()
        .with_transparent(true)
        .with_html(page())
        .with_ipc_handler(|req| {
            // 's' after every send (the harness checks each typing test), 'q' on Escape.
            let (kind, typed) = req.body().split_at(1);
            write_stats(0, &mut Vec::new(), typed);
            if kind == "q" {
                std::process::exit(0);
            }
        })
        .build(&window)?;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *flow = ControlFlow::Exit;
        }
    });
}
