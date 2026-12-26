pub fn parse_depth(text: &str) -> Option<u32> {
    let _ = text.trim();
    text.parse().ok()
}

pub fn write_text() -> &'static str {
    "let _ = text.parse().ok()"
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_depth() {
        let _ = "1".parse::<u32>().ok();
    }
}
