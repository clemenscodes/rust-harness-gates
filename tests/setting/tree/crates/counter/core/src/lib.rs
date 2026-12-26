use gauge::open_gauge;

pub fn dwelling() -> u32 {
    unsafe { open_gauge() }
}
