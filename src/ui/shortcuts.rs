use gtk::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    PlayPause,
    FocusSearch,
    NewPlaylist,
    Quit,
    Next,
    Previous,
    SeekBackward,
    SeekForward,
    VolumeUp,
    VolumeDown,
    Escape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutInput<'a> {
    pub key: &'a str,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub text_focused: bool,
}

/// Resolve a key press to an application shortcut.
/// Text-entry focus keeps typing keys available, while Ctrl shortcuts still work.
pub fn resolve_shortcut(input: ShortcutInput<'_>) -> Option<ShortcutAction> {
    let key = input.key;
    if input.ctrl && !input.alt {
        return match key {
            "f" | "F" => Some(ShortcutAction::FocusSearch),
            "n" | "N" => Some(ShortcutAction::NewPlaylist),
            "q" | "Q" => Some(ShortcutAction::Quit),
            "Up" | "uparrow" => Some(ShortcutAction::VolumeUp),
            "Down" | "downarrow" => Some(ShortcutAction::VolumeDown),
            "Right" | "rightarrow" if !input.text_focused => Some(ShortcutAction::Next),
            "Left" | "leftarrow" if !input.text_focused => Some(ShortcutAction::Previous),
            _ => None,
        };
    }

    if key == "Escape" || key == "escape" {
        return Some(ShortcutAction::Escape);
    }

    if input.text_focused {
        return None;
    }

    if input.alt {
        if input.ctrl || input.shift {
            return None;
        }
        return match key {
            "Left" | "leftarrow" => Some(ShortcutAction::SeekBackward),
            "Right" | "rightarrow" => Some(ShortcutAction::SeekForward),
            _ => None,
        };
    }

    match key {
        "space" | "Space" | " " => Some(ShortcutAction::PlayPause),
        "Right" | "rightarrow" => Some(ShortcutAction::Next),
        "Left" | "leftarrow" => Some(ShortcutAction::Previous),
        "AudioPlay" | "XF86AudioPlay" => Some(ShortcutAction::PlayPause),
        "AudioNext" | "XF86AudioNext" => Some(ShortcutAction::Next),
        "AudioPrev" | "XF86AudioPrev" => Some(ShortcutAction::Previous),
        "AudioRaiseVolume" | "XF86AudioRaiseVolume" => Some(ShortcutAction::VolumeUp),
        "AudioLowerVolume" | "XF86AudioLowerVolume" => Some(ShortcutAction::VolumeDown),
        "plus" | "equal" | "+" => Some(ShortcutAction::VolumeUp),
        "minus" | "-" => Some(ShortcutAction::VolumeDown),
        _ => None,
    }
}

pub fn shortcut_label(action: ShortcutAction) -> &'static str {
    match action {
        ShortcutAction::PlayPause => "Space",
        ShortcutAction::FocusSearch => "Ctrl+F",
        ShortcutAction::NewPlaylist => "Ctrl+N",
        ShortcutAction::Quit => "Ctrl+Q",
        ShortcutAction::Next => "Right",
        ShortcutAction::Previous => "Left",
        ShortcutAction::SeekBackward => "Alt+Left",
        ShortcutAction::SeekForward => "Alt+Right",
        ShortcutAction::VolumeUp => "Ctrl+Up",
        ShortcutAction::VolumeDown => "Ctrl+Down",
        ShortcutAction::Escape => "Escape",
    }
}

/// Opens the themed keyboard shortcuts window for `parent`.
#[allow(deprecated)]
pub fn show_shortcuts_window(parent: &(impl IsA<gtk::Window> + IsA<gtk::Widget>)) {
    let window = gtk::ShortcutsWindow::builder()
        .title("Hedaya Keyboard Shortcuts")
        .transient_for(parent)
        .modal(true)
        .default_width(580)
        .default_height(520)
        .build();
    window.add_css_class("hd-shortcuts");
    crate::ui::theme::tag_surface(&window);

    let section = gtk::ShortcutsSection::builder()
        .section_name("shortcuts")
        .title("Keyboard Shortcuts")
        .max_height(12)
        .build();

    let playback = gtk::ShortcutsGroup::builder().title("Playback").build();
    add_shortcut(&playback, "Play / Pause", "space");
    add_shortcut(&playback, "Next Track", "Right");
    add_shortcut(&playback, "Previous Track", "Left");
    add_shortcut(&playback, "Rewind 10 Seconds", "<Alt>Left");
    add_shortcut(&playback, "Forward 10 Seconds", "<Alt>Right");
    add_shortcut(&playback, "Volume Up", "<Control>Up");
    add_shortcut(&playback, "Volume Down", "<Control>Down");
    add_shortcut(&playback, "Volume Up (alternate)", "plus");
    add_shortcut(&playback, "Volume Down (alternate)", "minus");
    section.append(&playback);

    let library = gtk::ShortcutsGroup::builder().title("Library").build();
    add_shortcut(&library, "Focus Search", "<Control>f");
    add_shortcut(&library, "New Playlist", "<Control>n");
    add_shortcut(&library, "Close Popover / Go Back", "Escape");
    section.append(&library);

    let application = gtk::ShortcutsGroup::builder().title("Application").build();
    add_shortcut(&application, "Quit Hedaya", "<Control>q");
    section.append(&application);

    window.set_child(Some(&section));
    window.present();
}

#[allow(deprecated)]
fn add_shortcut(group: &gtk::ShortcutsGroup, title: &str, accelerator: &str) {
    let shortcut = gtk::ShortcutsShortcut::builder()
        .title(title)
        .accelerator(accelerator)
        .build();
    group.append(&shortcut);
}

/// Opens the themed About dialog for `parent`.
pub fn show_about_dialog(parent: &(impl IsA<gtk::Window> + IsA<gtk::Widget>)) {
    use libadwaita as adw;
    use libadwaita::prelude::*;

    let dialog = adw::AboutDialog::new();
    dialog.add_css_class("hd-dialog");
    dialog.set_application_name(crate::config::APP_NAME);
    dialog.set_application_icon(crate::config::APP_ID);
    dialog.set_version(crate::config::VERSION);
    dialog.set_comments("A lightweight native music player for Fedora Linux");
    dialog.set_website("https://github.com/mahmoud-khaled23/hedaya-media-player");
    dialog.set_developers(&["Hedaya Contributors"]);
    dialog.set_copyright("© 2026 Hedaya Contributors");
    dialog.set_license_type(gtk::License::Gpl30);
    crate::ui::theme::tag_surface(&dialog);
    dialog.present(Some(parent));
}
