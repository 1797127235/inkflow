//! Convert only presentation and committed text, never decoder rows or learning keys.
use zhhz::{Config, Converter};

thread_local! {
    static TRADITIONAL: Converter = Converter::new(Config::S2t);
}

pub fn convert(text: &mut String) {
    if !text.is_ascii() {
        *text = TRADITIONAL.with(|c| c.convert(text));
    }
}
