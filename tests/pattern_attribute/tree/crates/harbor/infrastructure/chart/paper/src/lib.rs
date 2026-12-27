pub struct Paper {
    ink: u8,
    pen: u8,
    #[cfg(target_os = "linux")]
    paper: u8,
}

impl From<Paper> for u8 {
    fn from(paper: Paper) -> Self {
        let Paper {
            ink,
            pen,
            #[cfg(target_os = "linux")]
            paper,
        } = paper;
        ink + pen + paper
    }
}
