/// The desktop's view of this screen (ferrotwin::desktop), exported for the generated
/// binary, which declares it by this name.
#[doc(hidden)]
#[allow(unused, clippy::all, non_snake_case)]
#[unsafe(no_mangle)]
pub fn __ferrotwin_desktop_capabilities_Capabilities() -> ::ferrotwin::desktop::Screen {
    use ::ferrotwin::desktop::gpui::prelude::*;
    use ::ferrotwin::desktop::gpui::{div, px, img};
    /// Each change the model tells, a frame.
    struct Relay;
    impl CapabilitiesObserver for Relay {
        fn changed(&self, _names: ::std::vec::Vec<::std::string::String>) {
            ::ferrotwin::desktop::refresh();
        }
    }
    static OBSERVED: ::std::sync::Once = ::std::sync::Once::new();
    let model = CapabilitiesModel::shared();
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
            .id(::ferrotwin::desktop::gpui::SharedString::new_static("e1"))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8f32))
            .children({
                let mut children: ::std::vec::Vec<
                    ::ferrotwin::desktop::gpui::AnyElement,
                > = ::std::vec::Vec::new();
                children
                    .push(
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
                                        div()
                                            .child(::std::string::String::from("Capabilities"))
                                            .text_size(px(28f32))
                                            .line_height(px(34f32))
                                            .font_weight(::ferrotwin::desktop::gpui::FontWeight::BOLD)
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
                                                                    "caps-pick-contact",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Pick a contact"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.pick_contact();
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
                                                                    "caps-pick-twice",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Pick twice"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.pick_contact_twice();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.contact_answers(),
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
                                                                    "caps-choose-photo",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Choose a photo"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.choose_photo();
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
                                                                    "caps-take-photo",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Take a photo"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.take_photo();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.photo_status(),
                                                ),
                                            )
                                            .text_size(px(16f32))
                                            .line_height(px(22f32))
                                            .into_any_element(),
                                    );
                                if model.has_photo() {
                                    children
                                        .push(
                                            div()
                                                .child(
                                                    ::ferrotwin::desktop::unsupported(
                                                        "Photo",
                                                        None,
                                                        Some(96f32 as f64),
                                                    ),
                                                )
                                                .into_any_element(),
                                        );
                                } else {}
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
                                                                    "caps-buzz",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Buzz"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.buzz();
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
                                                                    "caps-push",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Push notifications"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_push();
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
                                                                    "caps-lock",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Biometrics"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_lock();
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
                                                ::ferrotwin::__private::ViewText::view_text(&model.haptic()),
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
                                                                    "caps-track",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Send an event"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.track();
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
                                                                    "caps-sign-in",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Sign in"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_sign_in();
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
                                                                    "caps-map",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Map"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_places();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.analytics(),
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
                                                                    "caps-share-text",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Share text"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.share_text();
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
                                                                    "caps-share-file",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Share a file"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.share_file();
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
                                                                    "caps-share-files",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Three files"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.share_files();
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
                                                ::ferrotwin::__private::ViewText::view_text(&model.share()),
                                            )
                                            .text_size(px(16f32))
                                            .line_height(px(22f32))
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        {
                                            let set = {
                                                let model = model.clone();
                                                move |value: ::std::string::String| model.set_pasted(value)
                                            };
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    ui
                                                        .text_field(
                                                            &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                                "caps-paste",
                                                            ),
                                                            model.pasted(),
                                                            &::std::string::String::from("Paste here"),
                                                            set,
                                                            None,
                                                            &field_look,
                                                            window,
                                                            cx,
                                                        ),
                                                )
                                        }
                                            .w_full()
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        {
                                            let set = {
                                                let model = model.clone();
                                                move |value: ::std::string::String| {
                                                    model.set_secure_key(value)
                                                }
                                            };
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    ui
                                                        .text_field(
                                                            &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                                "secure-key",
                                                            ),
                                                            model.secure_key(),
                                                            &::std::string::String::from("Key (token)"),
                                                            set,
                                                            None,
                                                            &field_look,
                                                            window,
                                                            cx,
                                                        ),
                                                )
                                        }
                                            .w_full()
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        {
                                            let set = {
                                                let model = model.clone();
                                                move |value: ::std::string::String| {
                                                    model.set_secure_value(value)
                                                }
                                            };
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    ui
                                                        .text_field(
                                                            &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                                "secure-value",
                                                            ),
                                                            model.secure_value(),
                                                            &::std::string::String::from("Secret value"),
                                                            set,
                                                            None,
                                                            &field_look,
                                                            window,
                                                            cx,
                                                        ),
                                                )
                                        }
                                            .w_full()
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
                                                                    "secure-save",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Save"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.save_secret();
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
                                                                    "secure-load",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Load"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.load_secret();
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
                                                                    "secure-delete",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Delete"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.delete_secret();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.secure_status(),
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
                                                    &model.secure_timing(),
                                                ),
                                            )
                                            .text_size(px(12f32))
                                            .line_height(px(16f32))
                                            .text_color(ui.color((0xFF49454F, 0xFFCAC4D0)))
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        div()
                                            .child(
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.location_permission(),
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
                                                                    "location-current",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Where am I?"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.where_am_i();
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
                                                                    "location-follow",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Follow"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.follow();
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
                                                                    "location-stop",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Stop"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.stop_following();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.location_fix(),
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
                                                                    "web-browse",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Open a page"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_page();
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
                                                                    "web-not-web",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Open a file"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.open_file_url();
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
                                                ::ferrotwin::__private::ViewText::view_text(&model.web()),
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
                                                    &model.location_count_line(),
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
                                                                    "bg-sync",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Sync every 15 min"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Prominent,
                                                                &button_look,
                                                                move |_| {
                                                                    model.schedule_sync();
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
                                                                    "bg-long",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Long job in 1 h"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.schedule_cleanup();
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
                                                                    "bg-cancel",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Cancel"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.cancel_background();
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
                                                ::ferrotwin::__private::ViewText::view_text(
                                                    &model.background_status(),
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
                                                    &model.background_runs(),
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
                                                    &model.version_line(),
                                                ),
                                            )
                                            .text_size(px(12f32))
                                            .line_height(px(16f32))
                                            .text_color(ui.color((0xFF49454F, 0xFFCAC4D0)))
                                            .into_any_element(),
                                    );
                                children
                                    .push(
                                        div()
                                            .child(
                                                ::ferrotwin::desktop::unsupported(
                                                    "Native(\"TwinWebView\")",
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
                                                    &model.web_view_status(),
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
                                                    &model.web_view_messages_line(),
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
                                                        div()
                                                            .child(
                                                                ::ferrotwin::__private::ViewText::view_text(
                                                                    &model.web_view_loads_line(),
                                                                ),
                                                            )
                                                            .text_size(px(16f32))
                                                            .line_height(px(22f32))
                                                            .flex_none()
                                                            .into_any_element(),
                                                    );
                                                children
                                                    .push(
                                                        {
                                                            let model = model.clone();
                                                            ui.button(
                                                                &::ferrotwin::desktop::gpui::SharedString::new_static(
                                                                    "webview-ask",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Ask the page"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.ask_page();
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
                                                                    "webview-reload",
                                                                ),
                                                                ::ferrotwin::desktop::gpui::SharedString::from(
                                                                    ::std::string::String::from("Reload"),
                                                                ),
                                                                ::ferrotwin::desktop::ButtonKind::Plain,
                                                                &button_look,
                                                                move |_| {
                                                                    model.reload_page();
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
                            .pt(px(16f64 as f32))
                            .pb(px(16f64 as f32))
                            .pl(px(16f64 as f32))
                            .pr(px(16f64 as f32))
                            .into_any_element(),
                    );
                children
            })
            .size_full()
            .into_any_element()
    })
}
