mod quay;
mod mooring;

pub use quay::Quay;
pub use mooring::rope::Rope;
pub use std::fmt;
pub use harbor_application::Berth;
use std::collections::*;
use quay::*;

pub struct Ship { depth: u32 }

// a comment
/// a comment of documentation
impl Ship {
    pub fn berth(&self) -> Result<u32, u8> { Ok(1) }
    pub fn ships(&self) -> usize { 1_000 }
    pub fn count_ships(&self) -> usize { 0xff + 0xFFusize + 1u32 as usize }
    pub fn new(depth: u32) -> Self { Self { depth } }
    pub const fn with_depth(depth: u32) -> Self { Self { depth } }
    pub async fn moor(&self) -> impl Future<Output = Result<(), u8>> { todo!() }
    pub fn get_depth(&self) -> f32 { 1.0f32 + 1f64 as f32 }
    pub fn try_depth(&self) -> std::io::Result<u32> { Ok(self.depth as _) }
    fn take_ship<T: Fn(u8) -> Result<u8, u8>>(ship: T) -> u8 { ship(1).unwrap_or(0) }
    fn print_ship() {}
    fn last() {}
    fn done() {}
    fn quay(&self) -> u32 {
        let depth = 1;
        let first = depth;
        first
    }
    fn mooring(&self) -> bool {
        let depth = true;
        depth
    }
    fn moor_ship_quay(&self) -> u32 {
        let depth = 1;
        depth
    }
    fn rope(&self) -> u32 { self.depth }
    fn ropes(&self) -> u32 {
        match self {
            Self { .. } => 1,
        }
    }
}

impl From<u8> for Ship {
    fn from(depth: u8) -> Self {
        Self { depth: depth as u32 }
    }
}

impl std::ops::Add for Ship {
    type Output = Result<Ship, u8>;
    fn add(self, ship: Ship) -> Result<Ship, u8> { Ok(ship) }
}

const TWO: u32 = 2;
const HARBOUR: u32 = 2;
static mut MOORED: u32 = 0x1F;

mod util {}
mod load {}
mod rope_first {}
mod rope_last {}

fn moor_all(ship_moored: u32, helper: u32) -> u32 {
    let mooring = "https://example.org // no comment";
    let the_run_of_ship = 'x';
    let number_ship = b"/* no comment */";
    let Some(finished) = Some(1) else { return 1 };
    unsafe { MOORED = 1 };
    for ship_aimed in 0..1 { }
    let berth_ing = |asked: u32| asked;
    let (nine, setting) = (1, 2);
    1
}

#[component]
fn Quay() -> u32 {
    let depth = 1;
    depth
}

macro_rules! berth { ($depth:expr) => { $depth as u32 }; }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ship_that_nobody_moors_refuses() {
        let helper = std::process::Command::new("ship");
        let listener = TcpListener::bind("x");
        let depth = 1_0u8;
    }

    fn factory_unknown() {}
}
