//! Convert only presentation and committed text, never decoder rows or learning keys.
use zhhz::{Config, Converter};

thread_local! {
    static TRADITIONAL: Converter = Converter::new(Config::S2t);
}

pub fn prepare() {
    TRADITIONAL.with(|_| ());
}

pub fn convert(text: &mut String) {
    if !text.is_ascii() {
        *text = TRADITIONAL.with(|c| c.convert(text));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn phrases_and_mixed_text() {
        let mut s = "头发、发展与输入法 InkFlow 123".to_owned();
        super::convert(&mut s);
        assert_eq!(s, "頭髮、發展與輸入法 InkFlow 123");
    }
}
