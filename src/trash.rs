use std::path::PathBuf;
use crate::item::ItemType;

#[derive(Debug, Clone)]
pub struct TrashItem {
    pub name: String,
    pub path: PathBuf,
    pub added_at: String,
    pub item_type: ItemType,
    pub size: u64
}