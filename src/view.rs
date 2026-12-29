//! Native queue, reviewed destinations and explicit conversion.
use bd_convert::{
    convert,
    plan::{self, Plan, Preset},
};
use bd_gui::{
    ActionAvailability, ButtonVariant, Icon, Role, action_button, canvas_bg, col, color,
    drag_spacer, icon_button, keyboard_group, resize_grips, row, titlebar_shell,
};
use gpui::{
    Context, FocusHandle, PathPromptOptions, UniformListScrollHandle, Window, div, prelude::*, px,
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
impl gpui::Render for ConvertView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = !self.busy();
        let secondary = ButtonVariant::Secondary;
        let ready = self.plan.as_ref().map_or(0, |p| p.jobs.len());
        let rejected = self.plan.as_ref().map_or(0, |p| p.rejected.len());
        let client = matches!(
            window.window_decorations(),
            gpui::Decorations::Client { .. }
        );
        let controls = window.window_controls();
        let title = titlebar_shell()
            .child(div().child("Baby Dragon Convert"))
            .child(drag_spacer(client))
            .when(client, |d| {
                d.when(controls.minimize, |d| {
                    d.child(
                        icon_button("min", Icon::Minimize, "Minimize", false)
                            .on_click(|_, w, _| w.minimize_window()),
                    )
                })
                .when(controls.maximize, |d| {
                    d.child(
                        icon_button("max", Icon::Maximize, "Maximize or restore", false)
                            .on_click(|_, w, _| w.zoom_window()),
                    )
                })
                .child(
                    icon_button("close", Icon::Close, "Close", false).on_click(cx.listener(
                        |v, _, w, cx| {
                            if v.can_close(cx) {
                                w.remove_window()
                            }
                        },
                    )),
                )
            });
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
                d.child(
                    div()
                        .p_4()
                        .text_color(color(Role::Muted))
                        .child("Choose FLAC, WAV, AAC, Ogg, Opus, APE or other local audio files."),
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
            .child(title)
            .child(
                col()
                    .p_4()
                    .gap_3()
                    .child(div().text_size(px(23.)).child("Audio conversion"))
                    .child(
                        div().text_color(color(Role::Muted)).child(
                            "LAME MP3 · preserve tags and cover art · never replace originals",
                        ),
                    )
                    .child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "add",
                                "Add files…",
                                ButtonVariant::Primary,
                                avail(idle),
                                cx.listener(|v, _, _, cx| v.browse(false, false, cx)),
                            ))
                            .child(action_button(
                                "folder",
                                "Add folder…",
                                secondary,
                                avail(idle),
                                cx.listener(|v, _, _, cx| v.browse(true, false, cx)),
                            ))
                            .child(action_button(
                                "clear",
                                "Clear queue",
                                secondary,
                                avail(idle && !self.paths.is_empty()),
                                cx.listener(|v, _, _, cx| {
                                    v.paths.clear();
                                    v.invalidate();
                                    v.status = "Queue cleared.".into();
                                    cx.notify();
                                }),
                            ))
                            .child(div().flex_1())
                            .child(format!("{} files", self.paths.len())),
                    )
                    .child(row().gap_2().child("MP3 quality").children(
                        Preset::ALL.into_iter().enumerate().map(|(i, p)| {
                            action_button(
                                [
                                    "preset-v0",
                                    "preset-v2",
                                    "preset-320",
                                    "preset-256",
                                    "preset-192",
                                ][i],
                                p.label(),
                                if self.preset == p {
                                    ButtonVariant::Primary
                                } else {
                                    secondary
                                },
                                avail(idle),
                                cx.listener(move |v, _, _, cx| {
                                    v.preset = p;
                                    v.invalidate();
                                    cx.notify();
                                }),
                            )
                        }),
                    ))
                    .child(
                        row()
                            .gap_2()
                            .child(action_button(
                                "out",
                                "Output folder…",
                                secondary,
                                avail(idle),
                                cx.listener(|v, _, _, cx| v.browse(true, true, cx)),
                            ))
                            .child(action_button(
                                "alongside",
                                "Alongside source",
                                if self.out.is_none() {
                                    ButtonVariant::Primary
                                } else {
                                    secondary
                                },
                                avail(idle),
                                cx.listener(|v, _, _, cx| {
                                    v.out = None;
                                    v.invalidate();
                                    cx.notify();
                                }),
                            ))
                            .child(
                                div().flex_1().min_w(px(0.)).truncate().child(
                                    self.out
                                        .as_ref()
                                        .map_or("New MP3 next to each original".into(), |x| {
                                            x.display().to_string()
                                        }),
                                ),
                            ),
                    ),
            )
            .child(queue)
            .child(
                col()
                    .p_4()
                    .gap_2()
                    .bg(color(Role::Panel))
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .bg(color(Role::Raised))
                            .rounded_md()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(pct))
                                    .bg(color(Role::Accent))
                                    .rounded_md(),
                            ),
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
                            .child(format!(
                                "{} done · {} skipped · {} failed",
                                self.completed, rejected, self.failed
                            )),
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
                            .child(action_button(
                                "convert",
                                format!("Convert {ready} to MP3"),
                                ButtonVariant::Primary,
                                avail(idle && ready > 0 && self.results.is_empty()),
                                cx.listener(|v, _, _, cx| v.start(cx)),
                            ))
                            .child(action_button(
                                "cancel",
                                "Cancel",
                                secondary,
                                avail(self.cancel.is_some()),
                                cx.listener(|v, _, _, cx| v.cancel(cx)),
                            )),
                    ),
            )
            .children(resize_grips(window))
    }
}
