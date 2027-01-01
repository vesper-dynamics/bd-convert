//! Native queue, reviewed destinations and explicit conversion.
use bd_convert::{
    convert,
    plan::{self, Plan, Preset},
};
use bd_gui::{
    ActionAvailability, ButtonVariant, Role, action_button, canvas_bg, col, color, keyboard_group,
    prelude::*,
    resize_grips, row,
    ui::{
        Context, Decorations, FocusHandle, KeyDownEvent, MouseButton, PathPromptOptions, Render,
        UniformListScrollHandle, Window, deferred, div, px, relative,
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::Duration,
};

mod chrome;

enum Event {
    Found(Result<Vec<PathBuf>, String>),
    Begin(usize, String),
    Progress(f32),
    Finished(usize, Result<(), String>),
    Done,
}
pub struct ConvertView {
    paths: Vec<PathBuf>,
    out: Option<PathBuf>,
    preset: Preset,
    plan: Option<Plan>,
    status: String,
    rx: Option<Receiver<Event>>,
    cancel: Option<Arc<AtomicBool>>,
    picker: bool,
    more_open: bool,
    completed: usize,
    failed: usize,
    progress: f32,
    current: usize,
    results: Vec<String>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}
fn avail(v: bool) -> ActionAvailability {
    if v {
        ActionAvailability::Ready
    } else {
        ActionAvailability::Disabled
    }
}
impl ConvertView {
    pub fn new(paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut view = Self {
            paths: vec![],
            out: None,
            preset: Preset::V0,
            plan: None,
            status: "Add audio files or an album folder.".into(),
            rx: None,
            cancel: None,
            picker: false,
            more_open: false,
            completed: 0,
            failed: 0,
            progress: 0.,
            current: 0,
            results: vec![],
            focus,
            scroll: UniformListScrollHandle::new(),
        };
        if !paths.is_empty() {
            view.scan(paths);
        }
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(75))
                    .await;
                if weak.update(cx, |v, cx| v.poll(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        view
    }
    pub fn busy(&self) -> bool {
        self.rx.is_some() || self.picker
    }
    pub fn can_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.cancel.is_some() {
            self.cancel(cx);
            self.status = "Cancelling current conversion. Close again when it finishes.".into();
            cx.notify();
            false
        } else {
            true
        }
    }
    pub fn completed(&self) -> usize {
        self.completed
    }
    fn invalidate(&mut self) {
        self.plan = None;
        self.completed = 0;
        self.failed = 0;
        self.results.clear();
        self.progress = 0.;
    }
    fn scan(&mut self, paths: Vec<PathBuf>) {
        if self.rx.is_some() {
            return;
        }
        self.invalidate();
        self.status = "Scanning selected files…".into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(Event::Found(plan::discover(&paths)));
        });
    }
    fn browse(&mut self, folders: bool, output: bool, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.more_open = false;
        self.picker = true;
        let request = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: !output,
            prompt: Some(
                if output {
                    "Select an existing output folder"
                } else if folders {
                    "Add album folders (recursive)"
                } else {
                    "Add audio files"
                }
                .into(),
            ),
        });
        cx.spawn(async move |weak, cx| {
            let result = request.await;
            let _ = weak.update(cx, |v, cx| {
                v.picker = false;
                if let Ok(Ok(Some(paths))) = result {
                    if output {
                        v.out = paths.into_iter().next();
                        v.invalidate();
                    } else {
                        v.scan(paths);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub fn review(&mut self, cx: &mut Context<Self>) {
        if self.busy() || self.paths.is_empty() {
            return;
        }
        self.invalidate();
        match plan::make_plan(&self.paths, self.out.as_deref(), self.preset) {
            Ok(plan) => {
                self.status = format!(
                    "Review: {} ready, {} skipped. Convert writes only the destinations listed.",
                    plan.jobs.len(),
                    plan.rejected.len()
                );
                self.plan = Some(plan);
            }
            Err(e) => self.status = e,
        }
        cx.notify();
    }
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        let Some(plan) = self.plan.clone() else {
            return;
        };
        if plan.jobs.is_empty() {
            return;
        }
        self.completed = 0;
        self.failed = 0;
        self.results.clear();
        self.current = 0;
        self.progress = 0.;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            for (i, job) in plan.jobs.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if tx
                    .send(Event::Begin(
                        i,
                        job.source
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    ))
                    .is_err()
                {
                    break;
                }
                let progress = tx.clone();
                let result = convert::run(job, &cancel, move |p| {
                    let _ = progress.send(Event::Progress(p));
                });
                if tx.send(Event::Finished(i, result)).is_err() {
                    break;
                }
            }
            let _ = tx.send(Event::Done);
        });
        cx.notify();
    }
    fn poll(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        let mut end = false;
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                changed = true;
                match event {
                    Event::Found(r) => {
                        match r {
                            Ok(p) => {
                                self.paths.extend(p);
                                self.paths.sort();
                                self.paths.dedup();
                                self.status = format!(
                                    "{} audio files selected. Review before converting.",
                                    self.paths.len()
                                );
                            }
                            Err(e) => self.status = e,
                        }
                        end = true;
                    }
                    Event::Begin(i, name) => {
                        self.current = i;
                        self.progress = 0.;
                        self.status = format!("Encoding {name}");
                    }
                    Event::Progress(p) => self.progress = p,
                    Event::Finished(i, r) => {
                        self.current = i + 1;
                        self.progress = 0.;
                        match r {
                            Ok(()) => {
                                self.completed += 1;
                                self.results.push("Converted".into());
                            }
                            Err(e) => {
                                self.failed += 1;
                                self.results.push(format!("Not converted: {e}"));
                            }
                        }
                    }
                    Event::Done => {
                        self.status = format!(
                            "{} converted, {} failed or cancelled. Originals unchanged.",
                            self.completed, self.failed
                        );
                        end = true;
                    }
                }
            }
        }
        if end {
            self.rx = None;
            self.cancel = None;
        }
        if changed {
            cx.notify();
        }
    }
    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
            self.status = "Cancelling after current process exits…".into();
            cx.notify()
        }
    }
}
impl Drop for ConvertView {
    fn drop(&mut self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
        }
    }
}
impl Render for ConvertView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = !self.busy();
        let secondary = ButtonVariant::Secondary;
        let ready = self.plan.as_ref().map_or(0, |p| p.jobs.len());
        let rejected = self.plan.as_ref().map_or(0, |p| p.rejected.len());
        let client = matches!(window.window_decorations(), Decorations::Client { .. });
        let host = cx.entity();
        let count = self
            .plan
            .as_ref()
            .map_or(self.paths.len(), |p| p.jobs.len() + p.rejected.len());
        let list = bd_gui::interaction::virtual_list(
            "audio-queue",
            count,
            &self.scroll,
            move |i, _, cx| {
                let v = host.read(cx);
                let (name, detail, state) = if let Some(plan) = &v.plan {
                    if let Some(job) = plan.jobs.get(i) {
                        (
                            job.source.display().to_string(),
                            format!("→ {}", job.target.display()),
                            v.results.get(i).cloned().unwrap_or_else(|| "Ready".into()),
                        )
                    } else if let Some(item) = plan.rejected.get(i.saturating_sub(plan.jobs.len()))
                    {
                        (
                            item.path.display().to_string(),
                            item.reason.clone(),
                            "Skipped".into(),
                        )
                    } else {
                        (String::new(), String::new(), String::new())
                    }
                } else if let Some(path) = v.paths.get(i) {
                    (
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                        path.display().to_string(),
                        "Selected".into(),
                    )
                } else {
                    (String::new(), String::new(), String::new())
                };
                row()
                    .w_full()
                    .h(px(52.))
                    .gap_3()
                    .px_2()
                    .when(i % 2 == 0, |d| d.bg(color(Role::Panel)))
                    .child(
                        col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_1()
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(color(Role::Muted))
                                    .child(detail),
                            ),
                    )
                    .child(
                        div()
                            .max_w(px(240.))
                            .truncate()
                            .text_color(color(Role::Accent))
                            .child(state),
                    )
            },
        );
        let queue = div()
            .flex_1()
            .min_h(px(0.))
            .px_4()
            .when(count == 0, |d| {
                d.flex().items_center().justify_center().child(
                    col()
                        .gap_2()
                        .items_center()
                        .child(div().text_size(px(18.)).child("Choose audio files"))
                        .child(
                            div()
                                .text_color(color(Role::Muted))
                                .child("Add individual files or a folder to convert."),
                        ),
                )
            })
            .when(count > 0, |d| d.child(list));
        let pct = if ready == 0 {
            0.
        } else {
            ((self.current as f32 + self.progress) / ready as f32).clamp(0., 1.)
        };
        keyboard_group(col())
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(canvas_bg())
            .text_color(color(Role::Body))
            .gap_0()
            .when(
                client && !window.is_maximized() && !window.is_fullscreen(),
                |d| d.rounded_xl().overflow_hidden(),
            )
            .on_key_down(cx.listener(|v, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && v.more_open {
                    v.more_open = false;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(self.chrome(window, cx))
            .when(self.more_open, |d| {
                d.child(deferred(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(bd_gui::HEADER_HEIGHT + 1.))
                        .bottom_0()
                        .occlude()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|v, _, w, cx| {
                                v.more_open = false;
                                w.focus(&v.focus, cx);
                                cx.notify();
                            }),
                        ),
                ))
                .child(deferred(self.more(window, cx)).with_priority(1))
            })
            .child(queue)
            .child(
                col()
                    .p_4()
                    .gap_2()
                    .bg(color(Role::Panel))
                    .child(
                        row()
                            .gap_2()
                            .text_color(color(Role::Muted))
                            .text_size(px(12.))
                            .child(format!(
                                "{} · {} files",
                                self.preset.label(),
                                self.paths.len()
                            ))
                            .child(
                                div().flex_1().min_w(px(0.)).truncate().child(
                                    self.out
                                        .as_ref()
                                        .map_or("Save beside originals".into(), |p| {
                                            p.display().to_string()
                                        }),
                                ),
                            ),
                    )
                    .when(
                        self.cancel.is_some() || self.completed > 0 || self.failed > 0,
                        |d| {
                            d.child(
                                div()
                                    .h(px(4.))
                                    .w_full()
                                    .bg(color(Role::Raised))
                                    .rounded_md()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(pct))
                                            .bg(color(Role::Accent))
                                            .rounded_md(),
                                    ),
                            )
                        },
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .truncate()
                                    .child(self.status.clone()),
                            )
                            .when(rejected > 0 || self.completed > 0 || self.failed > 0, |d| {
                                d.child(format!(
                                    "{} done · {} skipped · {} failed",
                                    self.completed, rejected, self.failed
                                ))
                            }),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "review",
                                "Review destinations",
                                secondary,
                                avail(idle && !self.paths.is_empty()),
                                cx.listener(|v, _, _, cx| v.review(cx)),
                            ))
                            .when(self.plan.is_some(), |d| {
                                d.child(action_button(
                                    "convert",
                                    format!("Convert {ready} to MP3"),
                                    ButtonVariant::Primary,
                                    avail(idle && ready > 0 && self.results.is_empty()),
                                    cx.listener(|v, _, _, cx| v.start(cx)),
                                ))
                            })
                            .when(self.cancel.is_some(), |d| {
                                d.child(action_button(
                                    "cancel",
                                    "Cancel",
                                    secondary,
                                    avail(self.cancel.is_some()),
                                    cx.listener(|v, _, _, cx| v.cancel(cx)),
                                ))
                            }),
                    ),
            )
            .children(resize_grips(window))
    }
}
