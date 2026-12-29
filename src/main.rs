//! Native GPUI entry point and explicit headless CLI.
mod view;
use bd_convert::plan::{Preset, discover, make_plan};
use gpui::{App, AppContext};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
};

fn cli(args: Vec<std::ffi::OsString>) -> Result<(), String> {
    let mut paths = vec![];
    let mut output = None;
    let mut preset = Preset::V0;
    let mut apply = false;
    let mut it = args.into_iter();
    let mut literal = false;
    while let Some(arg) = it.next() {
        match arg.to_str() {
            Some("--") if !literal => literal = true,
            Some("--apply") if !literal => apply = true,
            Some("--output") if !literal => {
                output = Some(PathBuf::from(
                    it.next().ok_or("--output requires directory")?,
                ))
            }
            Some("--preset") if !literal => {
                preset = match it.next().as_deref().and_then(|s| s.to_str()) {
                    Some("v0") => Preset::V0,
                    Some("v2") => Preset::V2,
                    Some("320") => Preset::Cbr320,
                    Some("256") => Preset::Cbr256,
                    Some("192") => Preset::Cbr192,
                    _ => return Err("Choose v0, v2, 320, 256 or 192".into()),
                }
            }
            Some(x) if !literal && x.starts_with('-') => return Err(format!("Unknown option {x}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.is_empty() {
        return Err("Choose input files or folders".into());
    }
    let inputs = discover(&paths)?;
    let plan = make_plan(&inputs, output.as_deref(), preset)?;
    println!(
        "{} eligible · {} skipped · {}",
        plan.jobs.len(),
        plan.rejected.len(),
        preset.label()
    );
    for rejected in &plan.rejected {
        println!("SKIP {}: {}", rejected.path.display(), rejected.reason);
    }
    let mut failed = 0;
    let cancel = Arc::new(AtomicBool::new(false));
    for job in &plan.jobs {
        println!("{} -> {}", job.source.display(), job.target.display());
        if apply && let Err(e) = bd_convert::convert::run(job, &cancel, |_| {}) {
            eprintln!("FAILED: {e}");
            failed += 1;
        }
    }
    if !apply {
        println!("Preview only; provide --apply to encode new files.");
    }
    if failed != 0 {
        return Err(format!("{failed} conversion(s) failed"));
    }
    Ok(())
}
fn main() {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|s| s == "--help" || s == "-h") {
        println!(
            "bd-convert [INPUT...]
Native batch audio converter. Default LAME MP3 V0.
  bd-convert --cli [--preset v0|v2|320|256|192] [--output DIR] [--apply] INPUT...
  CLI previews unless --apply is specified; originals and existing files are never overwritten."
        );
        return;
    }
    if args.first().is_some_and(|s| s == "--cli") {
        args.remove(0);
        if let Err(e) = cli(args) {
            eprintln!("{e}");
            std::process::exit(1)
        }
        return;
    }
    let private = args.first().is_some_and(|s| s == "--headless-check");
    if private {
        args.remove(0);
    }
    let paths: Vec<_> = args.into_iter().map(PathBuf::from).collect();
    if private
        && (std::env::var("BD_CONVERT_TEST").as_deref() != Ok("private")
            || paths.len() != 1
            || !paths[0]
                .to_str()
                .is_some_and(|p| p.starts_with("/tmp/bd-convert-smoke.")))
    {
        eprintln!("Private fixture required");
        std::process::exit(2)
    }
    let app = if private {
        gpui_platform::headless()
    } else {
        bd_gui::application()
    };
    let passed = std::rc::Rc::new(std::cell::Cell::new(false));
    let result = passed.clone();
    app.run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        bd_gui::start_theme_sync(cx, bd_gui::DesktopTheme::Vesper, None);
        let spec = bd_gui::AppWindowSpec::standard("org.babydragon.convert").unwrap();
        let mut options = spec.options(cx, None);
        options.window_background = gpui::WindowBackgroundAppearance::Transparent;
        let opening = cx.open_window(options, move |w, cx| {
            w.set_window_title("Baby Dragon Convert");
            let entity = cx.new(|cx| view::ConvertView::new(paths, w, cx));
            let weak = entity.downgrade();
            w.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |v, cx| v.can_close(cx)).unwrap_or(true)
            });
            entity
        });
        cx.spawn(async move |cx| {
            let Ok(window) = opening.await else {
                cx.update(|cx| cx.quit());
                return;
            };
            cx.update(|cx| cx.activate(true));
            if private {
                let mut started = false;
                for tick in 0..250 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(40))
                        .await;
                    cx.update(|app| {
                        let _ = window.update(app, |v, _, cx| {
                            if !started && !v.busy() {
                                v.review(cx);
                                v.start(cx);
                                started = true;
                            }
                            if started && v.completed() == 1 && !v.busy() {
                                result.set(true);
                            }
                        });
                        if tick % 5 == 0 || result.get() {
                            let _ = app
                                .update_window(window.into(), |_, w, app| w.draw(app).clear(app));
                        }
                    });
                    if result.get() {
                        break;
                    }
                }
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    if private {
        assert!(passed.get(), "Native batch conversion did not complete");
        println!("PASS native GUI review and explicit conversion");
    }
}
