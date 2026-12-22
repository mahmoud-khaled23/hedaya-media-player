#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    PlayPause,
    FocusSearch,
    NewPlaylist,
    Quit,
    Next,
    Previous,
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
        ShortcutAction::VolumeUp => "Ctrl+Up",
        ShortcutAction::VolumeDown => "Ctrl+Down",
        ShortcutAction::Escape => "Escape",
    }
}
