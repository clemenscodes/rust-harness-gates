pub fn berth_count() -> usize {
    4
}

pub fn crane_count() -> usize {
    2
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_harbor_has_berths() {
        assert_eq!(super::berth_count(), crane::berth_count());
    }
}
