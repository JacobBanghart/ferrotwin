/// The desktop's view of this screen (ferrotwin::desktop), exported for the generated
/// binary, which declares it by this name.
#[doc(hidden)]
#[allow(unused, clippy::all, non_snake_case)]
#[unsafe(no_mangle)]
pub fn __ferrotwin_desktop_capabilities_Places() -> ::ferrotwin::desktop::Screen {
    use ::ferrotwin::desktop::gpui::prelude::*;
    use ::ferrotwin::desktop::gpui::{div, px, img};
    /// Each change the model tells, a frame.
    struct Relay;
    impl PlacesObserver for Relay {
        fn changed(&self, _names: ::std::vec::Vec<::std::string::String>) {
            ::ferrotwin::desktop::refresh();
        }
    }
    static OBSERVED: ::std::sync::Once = ::std::sync::Once::new();
    let model = PlacesModel::shared();
    OBSERVED.call_once(|| model.observe(::std::sync::Arc::new(Relay)));
    model.on_enter();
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
                                    "map-back",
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
                            .child(
                                ::ferrotwin::desktop::unsupported(
                                    "Native(\"TwinMap\")",
                                    None,
                                    None,
                                ),
                            )
                            .w_full()
                            .into_any_element(),
                    );
                children
                    .push(
                        div()
                            .child(
                                ::ferrotwin::__private::ViewText::view_text(
                                    &model.selected_line(),
                                ),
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
                                    &model.moved_line(),
                                ),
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
                                                    "map-fit",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Fit"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                &button_look,
                                                move |_| {
                                                    model.fit();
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
                                                    "map-go",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("St Paul's"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                &button_look,
                                                move |_| {
                                                    model.go_to_the_cathedral();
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
                                                    "map-me",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Me on it"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                &button_look,
                                                move |_| {
                                                    model.show_me();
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
                                                    "map-select",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Select Tower Bridge"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                &button_look,
                                                move |_| {
                                                    model.select_the_bridge();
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
                                                    "map-clear",
                                                ),
                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                    ::std::string::String::from("Select nothing"),
                                                ),
                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                &button_look,
                                                move |_| {
                                                    model.select_none();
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
            })
            .size_full()
            .pt(px(16f64 as f32))
            .pb(px(16f64 as f32))
            .pl(px(16f64 as f32))
            .pr(px(16f64 as f32))
            .into_any_element()
    })
}
