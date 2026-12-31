//! The way to the app while neither the main window nor the bubble can be seen.

use std::sync::Arc;

use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::{
    backend::{App, Signal},
    mode::Input,
    ui::ICON,
};

pub struct Tray {
    /// Gone from the tray when dropped.
    _icon: TrayIcon,
    enter: MenuItem,
}

impl Tray {
    /// Must be made on the interface's thread, whose messages it lives on.
    pub fn new(app: Arc<App>, name: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let enter = MenuItem::with_id("enter", "Hiện popup trong game", false, None);
        let open = MenuItem::with_id("open", "Mở cửa sổ", true, None);
        let quit = MenuItem::with_id("quit", "Thoát", true, None);
        let asked = app.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let signal = match event.id().as_ref() {
                "enter" => Signal::Input(Input::Enter {
                    watching: asked.can_enter(),
                }),
                "open" => Signal::Input(Input::Open),
                "quit" => Signal::Quit,
                _ => return,
            };
            asked.tell(signal);
        })));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                app.tell(Signal::Input(Input::Open));
            }
        }));
        let icon = TrayIconBuilder::new()
            .with_tooltip(name)
            .with_menu(Box::new(Menu::with_items(&[&enter, &open, &quit])?))
            .with_menu_on_left_click(false)
            .with_icon(Icon::from_rgba(ICON.to_vec(), 32, 32)?)
            .build()?;
        Ok(Self { _icon: icon, enter })
    }

    pub fn offer_game(&self, can: bool) {
        self.enter.set_enabled(can);
    }
}
