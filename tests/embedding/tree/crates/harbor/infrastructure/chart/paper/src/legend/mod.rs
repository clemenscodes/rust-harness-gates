const NAME_TEXT: &str = include_str!("../../tests/assets/name.txt");

#[cfg(any(test, feature = "fixture"))]
pub mod tests {
    pub const LEGEND_TEXT: &str = include_str!("../../tests/assets/legend.txt");
    pub const COAST_TEXT: &str = include_str!("../../assets/coast/line.txt");

    #[test]
    fn a_legend_has_a_name() {
        assert_eq!(include_str!("../../tests/assets/name.txt"), "");
    }
}
