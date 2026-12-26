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
    fn the_depth_of_a_text() {
        let _ = "1".parse::<u32>().ok();
    }

    #[test]
    fn the_rest_of_a_text() {}

    fn depth_of_text() {}
}
