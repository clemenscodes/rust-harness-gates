pub struct Dwelling;

#[cfg(feature = "fixture")]
pub struct FixtureDwelling;

#[cfg(any(test, feature = "fixture"))]
pub mod tests {
    #[cfg(test)]
    use super::*;

    pub mod fixture {
        use crate::dwelling::Dwelling;

        pub fn dwelling_factory() -> Dwelling {
            std::process::Command::new("dwelling");
            Dwelling
        }
    }

    #[test]
    fn a_dwelling() {}
}
