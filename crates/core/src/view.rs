//! What the wheel window is told to draw. It never carries a command or a path.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Hotkey,
    Drag,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelModel {
    pub session: u32,
    pub mode: Mode,
    pub title: String,
    pub waiting: bool,
    pub sets: Vec<ViewSet>,
    pub active_set: u8,
    pub note: Option<Note>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub text: String,
    pub undo: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewSet {
    pub id: String,
    pub name: String,
    pub slots: Vec<Option<ViewItem>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewItem {
    pub label: String,
    pub icon: String,
    pub hold: bool,
    pub lazy: bool,
    pub children: Option<Vec<ViewItem>>,
    pub default_child: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ItemRef {
    pub set: String,
    pub slot: u8,
    pub child: Option<u8>,
}
