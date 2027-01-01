use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;
use crate::fsinfo;
use crate::item::ItemType;
use crate::scrap::Scrap;
use crate::trash::TrashItem;

pub fn trash_path() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{}/.Trash", home)
}

pub fn check_trash_access() -> bool {
    match std::fs::read_dir(trash_path()) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => false,
        _ => true,
    }
}

#[derive(Debug, Default)]
pub struct DeleteReport {
    pub deleted: usize,
    pub freed: u64,
    pub failed: Vec<String>,
}

pub struct ScrapYard {
    junk: HashMap<ItemType, Scrap>,
}

impl ScrapYard {
    fn add_junk(&mut self, item: TrashItem) {
        self.junk
            .entry(item.item_type.clone())
            .or_insert_with(Scrap::new)
            .add_item(item);
    }

    pub fn get_type_count(&self, item_type: &ItemType) -> usize {
        self.junk
            .get(item_type)
            .map(|scrap| scrap.items.len())
            .unwrap_or(0)
    }

    pub fn get_item_at(&self, item_type: &ItemType, index: usize) -> Option<&TrashItem> {
        self.junk
            .get(item_type)
            .and_then(|scrap| scrap.items.values().nth(index))
    }

    pub fn iter_items(&self, item_type: &ItemType) -> impl Iterator<Item = &TrashItem> {
        self.junk
            .get(item_type)
            .into_iter()
            .flat_map(|scrap| scrap.items.values())
    }

    pub fn build(trash: &Path) -> ScrapYard {
        let mut scrapy = ScrapYard { junk: HashMap::new() };

        let Ok(entries) = std::fs::read_dir(trash) else {
            return scrapy;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            if name.starts_with('.') {
                continue;
            }

            // The item may have disappeared since the directory was read.
            let Ok(meta) = entry.metadata() else {
                continue;
            };

            let ext = path.extension()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default();

            let item_type = ItemType::from_extension(&ext, meta.is_dir());

            let added_at = fsinfo::date_added(&path)
                .or_else(|| meta.modified().ok())
                .map(format_time)
                .unwrap_or_else(|| "Unknown".to_string());

            let size = fsinfo::total_size(&path);

            scrapy.add_junk(TrashItem { name, path, added_at, item_type, size });
        }
        scrapy
    }

    pub fn size(&self) -> u64 {
        self.junk
            .values()
            .flat_map(|scrap| scrap.items.values())
            .map(|item| item.size)
            .sum()
    }

    /// Item count and total size of one category, or of everything when `item_type` is `None`.
    pub fn summary(&self, item_type: Option<&ItemType>) -> (usize, u64) {
        self.junk
            .iter()
            .filter(|(kind, _)| item_type.is_none_or(|wanted| wanted == *kind))
            .flat_map(|(_, scrap)| scrap.items.values())
            .fold((0, 0), |(count, size), item| (count + 1, size + item.size))
    }

    /// Permanently deletes one category, or everything when `item_type` is `None`.
    /// Items that could not be deleted stay in the list.
    pub fn delete(&mut self, item_type: Option<&ItemType>) -> DeleteReport {
        let mut report = DeleteReport::default();

        for (kind, scrap) in self.junk.iter_mut() {
            if item_type.is_some_and(|wanted| wanted != kind) {
                continue;
            }
            scrap.items.retain(|name, item| match fsinfo::remove(&item.path) {
                Ok(()) => {
                    report.deleted += 1;
                    report.freed += item.size;
                    false
                }
                Err(e) => {
                    report.failed.push(format!("{name}: {e}"));
                    // A folder may have been partly removed before the error.
                    item.size = fsinfo::total_size(&item.path);
                    true
                }
            });
        }
        report
    }
}

fn format_time(time: SystemTime) -> String {
    let datetime: chrono::DateTime<chrono::Local> = time.into();
    datetime.format("%Y-%m-%d %H:%M").to_string()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// A throwaway folder standing in for the Trash, removed on drop.
    pub struct FakeTrash(pub PathBuf);

    impl FakeTrash {
        pub fn new(test: &str) -> Self {
            let root = std::env::temp_dir().join(format!("scrap-{}-{test}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            FakeTrash(root)
        }

        pub fn file(&self, name: &str, bytes: usize) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![0u8; bytes]).unwrap();
            path
        }
    }

    impl Drop for FakeTrash {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn folder_size_includes_contents() {
        let trash = FakeTrash::new("size");
        trash.file("project/a.bin", 100);
        trash.file("project/deep/b.bin", 200);

        assert_eq!(ScrapYard::build(&trash.0).size(), 300);
    }

    #[test]
    fn delete_by_type_leaves_other_types() {
        let trash = FakeTrash::new("by-type");
        let image = trash.file("a.png", 10);
        let doc = trash.file("b.txt", 20);
        let mut yard = ScrapYard::build(&trash.0);

        let report = yard.delete(Some(&ItemType::Image));

        assert_eq!((report.deleted, report.freed), (1, 10));
        assert!(!image.exists());
        assert!(doc.exists());
        assert_eq!(yard.size(), 20);
    }

    #[test]
    fn symlinks_are_removed_without_touching_their_target() {
        let outside = FakeTrash::new("link-target");
        let keep = outside.file("keep.txt", 50);
        let trash = FakeTrash::new("link");
        std::os::unix::fs::symlink(&outside.0, trash.0.join("shortcut")).unwrap();
        let mut yard = ScrapYard::build(&trash.0);

        let report = yard.delete(None);

        assert_eq!(report.deleted, 1);
        assert!(keep.exists());
    }

    #[test]
    fn failed_deletes_stay_listed() {
        let trash = FakeTrash::new("failed");
        let file = trash.file("a.txt", 10);
        let mut yard = ScrapYard::build(&trash.0);
        // Point the item below a regular file so that removing it fails, even as root.
        for scrap in yard.junk.values_mut() {
            for item in scrap.items.values_mut() {
                item.path = file.join("child");
            }
        }

        let report = yard.delete(None);

        assert_eq!(report.deleted, 0);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(yard.summary(None).0, 1);
    }
}
