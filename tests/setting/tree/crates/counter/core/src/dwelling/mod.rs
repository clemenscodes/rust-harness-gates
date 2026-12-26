pub struct Dwelling;

#[cfg(feature = "fixture")]
pub struct FixtureDwelling;

#[cfg(any(test, feature = "fixture"))]
pub mod fixture {
    use super::Dwelling;

    pub fn dwelling_factory() -> Dwelling {
        std::process::Command::new("dwelling");
        Dwelling
    }
}

#[cfg(test)]
mod tests {
    use crate::fixture;

    #[test]
    fn a_dwelling() {}
}
