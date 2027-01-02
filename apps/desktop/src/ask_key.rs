//! The Linux key window. A separate process that Core's key helper starts, without a WebView.
use gtk::{glib, pango, prelude::*};
use std::io::Write;

/// Writes the key to standard output. Nothing is written when the Owner cancels.
pub fn run(target: &str) -> i32 {
    if gtk::init().is_err() {
        return 1;
    }
    let dialog = gtk::Dialog::with_buttons(
        Some("Arch · 綁定或更新金鑰"),
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        &[
            ("取消", gtk::ResponseType::Cancel),
            ("儲存至系統憑證庫", gtk::ResponseType::Accept),
        ],
    );
    dialog.set_default_response(gtk::ResponseType::Accept);
    dialog.set_keep_above(true);
    dialog.set_position(gtk::WindowPosition::Center);
    dialog.set_default_size(480, -1);
    let hint = gtk::Label::new(Some(
        "請確認下列目標後輸入金鑰。儲存會覆寫這個目標原有的金鑰。",
    ));
    let target = gtk::Label::new(Some(target));
    target.set_selectable(true);
    target.set_can_focus(false);
    let field = gtk::Entry::new();
    field.set_visibility(false);
    field.set_input_purpose(gtk::InputPurpose::Password);
    field.set_placeholder_text(Some("金鑰"));
    field.set_activates_default(true);
    dialog.set_response_sensitive(gtk::ResponseType::Accept, false);
    field.connect_changed(glib::clone!(
        #[weak]
        dialog,
        move |field| {
            let filled = !field.text().trim().is_empty();
            dialog.set_response_sensitive(gtk::ResponseType::Accept, filled);
        }
    ));
    let content = dialog.content_area();
    content.set_spacing(14);
    content.set_border_width(18);
    for label in [&hint, &target] {
        label.set_xalign(0.0);
        label.set_line_wrap(true);
        label.set_line_wrap_mode(pango::WrapMode::WordChar);
        label.set_max_width_chars(56);
        content.add(label);
    }
    content.add(&field);
    dialog.show_all();
    field.grab_focus();
    if dialog.run() != gtk::ResponseType::Accept {
        return 0;
    }
    let written = std::io::stdout().write_all(field.text().trim().as_bytes());
    field.set_text("");
    i32::from(written.is_err())
}
