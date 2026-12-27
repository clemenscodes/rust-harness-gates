#[derive(Props, Clone, PartialEq)]
pub struct CardView {
    berth: u8,
}

#[derive(Clone, PartialEq)]
pub struct CardModel {
    berth: u8,
}

#[derive(Clone, PartialEq, dioxus::prelude::Props)]
#[allow(dead_code)]
pub struct ShipModel {
    berth: u8,
}

#[derive(Props, Clone, PartialEq)]
struct PanelModel<Berth> {
    berth: Berth,
}
