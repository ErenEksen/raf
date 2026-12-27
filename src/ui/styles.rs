use std::cell::RefCell;

use gtk::gdk;

pub struct Styles {
    tokens: gtk::CssProvider,
    user: gtk::CssProvider,
    shown_tokens: RefCell<String>,
}

impl Styles {
    pub fn install(display: &gdk::Display) -> Self {
        let tokens = gtk::CssProvider::new();
        let base = gtk::CssProvider::new();
        let user = gtk::CssProvider::new();
        base.load_from_string(include_str!("style.css"));
        for (provider, priority) in [
            (&tokens, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION),
            (&base, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION),
            (&user, gtk::STYLE_PROVIDER_PRIORITY_USER),
        ] {
            gtk::style_context_add_provider_for_display(display, provider, priority);
        }
        Self {
            tokens,
            user,
            shown_tokens: RefCell::default(),
        }
    }

    pub fn set_tokens(&self, css: &str) {
        if *self.shown_tokens.borrow() == css {
            return;
        }
        self.tokens.load_from_string(css);
        self.shown_tokens.replace(css.to_string());
    }

    pub fn set_user_styles(&self, css: &str) {
        self.user.load_from_string(css);
    }
}
