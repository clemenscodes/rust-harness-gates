mod legend;

const COAST_TEXT: &str = include_str!("../assets/coast/line.txt");
const COAST_BYTES: &[u8] = include_bytes!("../assets/coastline.txt");
const LEGEND_TEXT: &str = include_str!("legend/legend.txt");
const MANIFEST_TEXT: &str = include_str!("../Cargo.toml");
const DEPTH_TEXT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../depth.txt"));
const BUILD_TEXT: &str = include_str!(concat!(env!("OUT_DIR"), "/build.txt"));

#[cfg(test)]
mod tests {
    #[test]
    fn a_chart_has_a_coast() {
        assert_eq!(include_str!("../tests/assets/coast.txt"), "");
        assert_eq!(include_str!("../tests/coast.txt"), "");
        assert_eq!(include_str!("../assets/coast/line.txt"), "");
    }
}
