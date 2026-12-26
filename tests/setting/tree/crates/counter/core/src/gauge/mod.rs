#[cfg(test)]
pub(crate) mod tests {
    use crate::dwelling::tests::fixture::Dwelling;
    use crate::tests::fixture;
    use crate::{dwelling, tests::helper};
    use super::super::tests::fixture::Dwelling;

    pub(crate) mod fixture {
        pub(crate) fn dwelling() {}
    }

    #[test]
    fn a_dwelling() {
        let dwelling = crate::tests::fixture::dwelling();
    }
}
