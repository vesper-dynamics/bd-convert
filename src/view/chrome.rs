//! Unified application header and anchored conversion options.
use super::{ConvertView, avail};
use bd_convert::plan::Preset;
use bd_gui::{
    ButtonVariant, HEADER_HEIGHT, Icon, Role, action_button, card, col, color, drag_spacer,
    header_menu_right, header_window_buttons, icon_button, row, section_label, titlebar_shell,
};
use gpui::{Context, Div, IntoElement, Window, div, prelude::*, px};

impl ConvertView {
    pub(super) fn chrome(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let client = matches!(
            window.window_decorations(),
            gpui::Decorations::Client { .. }
        );
        titlebar_shell()
            .child(div().px_1().flex_none().child("Convert"))
            .child(action_button(
                "add",
                "Add files…",
                ButtonVariant::Ghost,
                avail(!self.busy()),
                cx.listener(|v, _, _, cx| v.browse(false, false, cx)),
            ))
            .child(action_button(
                "folder",
                "Add folder…",
                ButtonVariant::Ghost,
                avail(!self.busy()),
                cx.listener(|v, _, _, cx| v.browse(true, false, cx)),
            ))
            .child(drag_spacer(client))
            .child(
                icon_button("more", Icon::Menu, "Conversion options", self.more_open).on_click(
                    cx.listener(|v, _, _, cx| {
                        v.more_open = !v.more_open;
                        cx.notify();
                    }),
                ),
            )
            .child(header_window_buttons(
                window,
                cx.listener(|v, _, w, cx| {
                    if v.can_close(cx) {
                        w.remove_window()
                    }
                }),
            ))
    }

    pub(super) fn more(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let idle = !self.busy();
        card()
            .id("conversion-options")
            .absolute()
            .top(px(HEADER_HEIGHT + 1.))
            .right(header_menu_right(window))
            .w(px(260.))
            .max_w((window.viewport_size().width - px(120.)).max(px(150.)))
            .max_h((window.viewport_size().height - px(70.)).max(px(100.)))
            .overflow_y_scroll()
            .occlude()
            .shadow_lg()
            .p_2()
            .child(
                col()
                    .gap_1()
                    .child(section_label("MP3 quality"))
                    .children(Preset::ALL.into_iter().enumerate().map(|(i, preset)| {
                        action_button(
                            [
                                "preset-v0",
                                "preset-v2",
                                "preset-320",
                                "preset-256",
                                "preset-192",
                            ][i],
                            preset.label(),
                            if self.preset == preset {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Ghost
                            },
                            avail(idle),
                            cx.listener(move |v, _, w, cx| {
                                if v.busy() {
                                    return;
                                }
                                v.preset = preset;
                                v.invalidate();
                                v.more_open = false;
                                w.focus(&v.focus, cx);
                                cx.notify();
                            }),
                        )
                    }))
                    .child(section_label("Save to"))
                    .child(action_button(
                        "out",
                        "Choose folder…",
                        ButtonVariant::Ghost,
                        avail(idle),
                        cx.listener(|v, _, _, cx| v.browse(true, true, cx)),
                    ))
                    .child(action_button(
                        "alongside",
                        "Beside originals",
                        if self.out.is_none() {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Ghost
                        },
                        avail(idle),
                        cx.listener(|v, _, w, cx| {
                            if v.busy() {
                                return;
                            }
                            v.out = None;
                            v.invalidate();
                            v.more_open = false;
                            w.focus(&v.focus, cx);
                            cx.notify();
                        }),
                    ))
                    .child(
                        row()
                            .text_color(color(Role::Muted))
                            .text_size(px(12.))
                            .child("Originals remain unchanged."),
                    )
                    .child(bd_gui::divider_h())
                    .child(action_button(
                        "clear",
                        "Clear queue",
                        ButtonVariant::Ghost,
                        avail(idle && !self.paths.is_empty()),
                        cx.listener(|v, _, w, cx| {
                            if v.busy() {
                                return;
                            }
                            v.paths.clear();
                            v.invalidate();
                            v.status = "Queue cleared.".into();
                            v.more_open = false;
                            w.focus(&v.focus, cx);
                            cx.notify();
                        }),
                    )),
            )
    }
}
