use std::path::Path;
use ratatui::widgets::ListState;
use crate::item::ItemType;
use crate::scrap_yard::{ScrapYard, trash_path};
use crate::trash::TrashItem;

#[derive(Debug, Clone, PartialEq)]
pub enum QueryCommand {
    DeleteAll,
    DeleteByType(ItemType),
    Invalid,
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputMode {
    Normal,
    Query,
    Confirm,
}

pub struct Status {
    pub text: String,
    pub is_error: bool,
}

pub struct App {
    pub scrap_yard: ScrapYard,
    pub list_state: ListState,
    pub selected_tab: usize,
    pub tabs: Vec<ItemType>,
    pub query: String,
    pub query_command: QueryCommand,
    pub input_mode: InputMode,
    pub should_quit: bool,
    pub status: Option<Status>,
}

impl App {
    pub fn new() -> Self {
        Self::with_yard(ScrapYard::build(Path::new(&trash_path())))
    }

    pub fn with_yard(scrap_yard: ScrapYard) -> Self {
        let tabs = vec![
            ItemType::Folder,
            ItemType::Code,
            ItemType::Document,
            ItemType::Image,
            ItemType::Video,
            ItemType::Audio,
            ItemType::Archive,
            ItemType::Other,
        ];

        let mut app = App {
            scrap_yard,
            list_state: ListState::default(),
            selected_tab: 0,
            tabs,
            query: String::new(),
            query_command: QueryCommand::Empty,
            input_mode: InputMode::Normal,
            should_quit: false,
            status: None,
        };
        app.skip_empty_tab();
        app
    }

    pub fn enter_query_mode(&mut self) {
        self.input_mode = InputMode::Query;
        self.status = None;
    }

    pub fn exit_query_mode(&mut self) {
        self.input_mode = InputMode::Normal;
        self.query.clear();
        self.query_command = QueryCommand::Empty;
    }

    pub fn query_push(&mut self, c: char) {
        self.query.push(c);
        self.validate_query();
    }

    pub fn query_pop(&mut self) {
        self.query.pop();
        self.validate_query();
    }

    fn validate_query(&mut self) {
        let q = self.query.trim().to_lowercase();
        
        if q.is_empty() {
            self.query_command = QueryCommand::Empty;
            return;
        }

        if q == "delete all" {
            self.query_command = QueryCommand::DeleteAll;
            return;
        }

        if q.starts_with("delete ") {
            let type_str = q.strip_prefix("delete ").unwrap_or("");
            if let Some(item_type) = Self::parse_item_type(type_str) {
                self.query_command = QueryCommand::DeleteByType(item_type);
                return;
            }
        }

        self.query_command = QueryCommand::Invalid;
    }

    fn parse_item_type(s: &str) -> Option<ItemType> {
        match s.trim().to_lowercase().as_str() {
            "folders" | "folder" => Some(ItemType::Folder),
            "code" => Some(ItemType::Code),
            "docs" | "documents" | "document" => Some(ItemType::Document),
            "images" | "image" => Some(ItemType::Image),
            "video" | "videos" => Some(ItemType::Video),
            "audio" => Some(ItemType::Audio),
            "archives" | "archive" => Some(ItemType::Archive),
            "other" => Some(ItemType::Other),
            _ => None,
        }
    }

    pub fn is_query_valid(&self) -> bool {
        matches!(self.query_command, QueryCommand::DeleteAll | QueryCommand::DeleteByType(_))
    }

    /// The category a delete command targets; `None` means everything.
    fn target(&self) -> Option<&ItemType> {
        match &self.query_command {
            QueryCommand::DeleteByType(item_type) => Some(item_type),
            _ => None,
        }
    }

    /// Item count and size that the pending command would delete.
    pub fn pending_summary(&self) -> (usize, u64) {
        self.scrap_yard.summary(self.target())
    }

    /// First step of running a query: show what would be deleted and wait for a yes.
    pub fn request_confirmation(&mut self) {
        if !self.is_query_valid() {
            return;
        }
        if self.pending_summary().0 == 0 {
            self.status = Some(Status { text: "Nothing to delete".to_string(), is_error: false });
            self.exit_query_mode();
            return;
        }
        // Show the affected category so the list previews what will be deleted.
        if let Some(index) = self.target().and_then(|t| self.tabs.iter().position(|tab| tab == t)) {
            self.selected_tab = index;
            self.reset_selection();
        }
        self.input_mode = InputMode::Confirm;
    }

    pub fn confirm_delete(&mut self) {
        if self.input_mode != InputMode::Confirm {
            return;
        }
        let target = self.target().cloned();
        let report = self.scrap_yard.delete(target.as_ref());

        self.status = Some(match report.failed.first() {
            None => Status {
                text: format!("Deleted {} item(s), freed {}", report.deleted, crate::ui::format_bytes(report.freed)),
                is_error: false,
            },
            Some(first) => Status {
                text: format!("Deleted {}, failed {}: {first}", report.deleted, report.failed.len()),
                is_error: true,
            },
        });
        self.exit_query_mode();
        self.skip_empty_tab();
    }

    pub fn current_item_type(&self) -> &ItemType {
        &self.tabs[self.selected_tab]
    }

    pub fn current_items_count(&self) -> usize {
        self.scrap_yard.get_type_count(self.current_item_type())
    }

    pub fn get_item_at(&self, index: usize) -> Option<&TrashItem> {
        self.scrap_yard.get_item_at(self.current_item_type(), index)
    }

    pub fn get_selected_item(&self) -> Option<&TrashItem> {
        self.list_state.selected().and_then(|i| self.get_item_at(i))
    }

    fn reset_selection(&mut self) {
        let count = self.current_items_count();
        self.list_state.select(if count == 0 { None } else { Some(0) });
    }

    /// Moves off an empty category, if any category has items.
    fn skip_empty_tab(&mut self) {
        if self.current_items_count() == 0 {
            self.step_tab(1);
        } else {
            self.reset_selection();
        }
    }

    /// Moves `step` tabs at a time until it reaches a category with items.
    fn step_tab(&mut self, step: usize) {
        let len = self.tabs.len();
        for offset in 1..=len {
            let index = (self.selected_tab + offset * step) % len;
            if self.scrap_yard.get_type_count(&self.tabs[index]) > 0 {
                self.selected_tab = index;
                break;
            }
        }
        self.reset_selection();
    }

    pub fn next_tab(&mut self) {
        self.step_tab(1);
    }

    pub fn prev_tab(&mut self) {
        self.step_tab(self.tabs.len() - 1);
    }

    pub fn next_item(&mut self) {
        let count = self.current_items_count();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => if i >= count - 1 { 0 } else { i + 1 },
            None => 0,
        };
        self.list_state.select(Some(i));
    }

    pub fn prev_item(&mut self) {
        let count = self.current_items_count();
        if count == 0 {
            return;
        }
        let i = match self.list_state.selected() {
            Some(i) => if i == 0 { count - 1 } else { i - 1 },
            None => 0,
        };
        self.list_state.select(Some(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scrap_yard::tests::FakeTrash;

    fn type_query(app: &mut App, query: &str) {
        app.enter_query_mode();
        query.chars().for_each(|c| app.query_push(c));
    }

    #[test]
    fn nothing_is_deleted_before_confirmation() {
        let trash = FakeTrash::new("confirm");
        let file = trash.file("a.txt", 10);
        let mut app = App::with_yard(ScrapYard::build(&trash.0));

        type_query(&mut app, "delete all");
        app.request_confirmation();
        assert_eq!(app.input_mode, InputMode::Confirm);
        assert!(file.exists());

        app.confirm_delete();
        assert!(!file.exists());
    }

    #[test]
    fn tabs_skip_empty_categories() {
        let trash = FakeTrash::new("tabs");
        trash.file("a.txt", 1);
        trash.file("b.mp3", 1);
        let mut app = App::with_yard(ScrapYard::build(&trash.0));

        assert_eq!(*app.current_item_type(), ItemType::Document);
        app.next_tab();
        assert_eq!(*app.current_item_type(), ItemType::Audio);
        app.next_tab();
        assert_eq!(*app.current_item_type(), ItemType::Document);
        app.prev_tab();
        assert_eq!(*app.current_item_type(), ItemType::Audio);
    }
}
