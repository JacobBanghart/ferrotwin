/// The desktop's view of this screen (ferrotwin::desktop), exported for the generated
/// binary, which declares it by this name.
#[doc(hidden)]
#[allow(unused, clippy::all, non_snake_case)]
#[unsafe(no_mangle)]
pub fn __ferrotwin_desktop_capabilities_Lock() -> ::ferrotwin::desktop::Screen {
    use ::ferrotwin::desktop::gpui::prelude::*;
    use ::ferrotwin::desktop::gpui::{div, px, img};
    /// Each change the model tells, a frame.
    struct Relay;
    impl LockObserver for Relay {
        fn changed(&self, _names: ::std::vec::Vec<::std::string::String>) {
            ::ferrotwin::desktop::refresh();
        }
    }
    static OBSERVED: ::std::sync::Once = ::std::sync::Once::new();
    let model = LockModel::shared();
    OBSERVED.call_once(|| model.observe(::std::sync::Arc::new(Relay)));
    let button_look = ::ferrotwin::desktop::ButtonLook {
        accent: (0xFF6750A4, 0xFFD0BCFF),
        on_accent: (0xFFFFFFFF, 0xFF381E72),
        destructive: (0xFFB3261E, 0xFFF2B8B5),
        border: (0xFFCAC4D0, 0xFF49454F),
    };
    let field_look = ::ferrotwin::desktop::FieldLook {
        accent: (0xFF6750A4, 0xFFD0BCFF),
        border: (0xFFCAC4D0, 0xFF49454F),
        fill: (0xFFF3EDF7, 0xFF2B2930),
    };
    ::ferrotwin::desktop::Screen::new(move |ui, window, cx| {
        let model = &model;
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12f32))
            .children({
                let mut children: ::std::vec::Vec<
                    ::ferrotwin::desktop::gpui::AnyElement,
                > = ::std::vec::Vec::new();
                children
                    .push(
                        {
                            let model = model.clone();
                            ui.button(
                                &::ferrotwin::desktop::gpui::SharedString::new_static(
                                    "bio-back",
                                ),
                                ::ferrotwin::desktop::gpui::SharedString::from(
                                    ::std::string::String::from("‹ Back"),
                                ),
                                ::ferrotwin::desktop::ButtonKind::Plain,
                                &button_look,
                                move |_| {
                                    model.back();
                                },
                            )
                        }
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .child(::std::string::String::from("Biometrics"))
                            .text_size(px(28f32))
                            .line_height(px(34f32))
                            .font_weight(::ferrotwin::desktop::gpui::FontWeight::BOLD)
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .child(
                                ::ferrotwin::__private::ViewText::view_text(&model.can()),
                            )
                            .text_size(px(16f32))
                            .line_height(px(22f32))
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8f32))
                            .children({
                                let mut children: ::std::vec::Vec<
                                    ::ferrotwin::desktop::gpui::AnyElement,
                                > = ::std::vec::Vec::new();
                                children
                                    .push(
                                        {
                                            let model = model.clone();
                                            ui.button(
                                                &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                    "bio-unlock",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Unlock"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                &button_look,
                                                move |_| {
                                                    model.unlock();
                                                },
                                            )
                                        }
                                            .flex_none()
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        {
                                            let model = model.clone();
                                            ui.button(
                                                &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                    "bio-unlock-pin",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Unlock or PIN"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                &button_look,
                                                move |_| {
                                                    model.unlock_or_pin();
                                                },
                                            )
                                        }
                                            .flex_none()
                                            .into_any_element(),
                                    );
                                children
                            })
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .child(
                                ::ferrotwin::__private::ViewText::view_text(&model.status()),
                            )
                            .text_size(px(16f32))
                            .line_height(px(22f32))
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .child(
                                ::ferrotwin::__private::ViewText::view_text(
                                    &model.answers_line(),
                                ),
                            )
                            .text_size(px(16f32))
                            .line_height(px(22f32))
                            .into_any_element(),
                    );
                children
            })
            .size_full()
            .pt(px(16f64 as f32))
            .pb(px(16f64 as f32))
            .pl(px(16f64 as f32))
            .pr(px(16f64 as f32))
            .into_any_element()
    })
}
