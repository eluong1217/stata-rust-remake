mod code;
mod text;

use std::{
    fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};

use crate::shell::Shell;

#[derive(Default)]
pub(crate) struct Tab {
    pub(crate) text: String,
    id: usize,
    path: Option<PathBuf>,
    saved: String,
    cursor: CCursorRange,
    reveal_cursor: bool,
}

impl Tab {
    pub(crate) fn file_name(&self) -> String {
        self.path
            .as_deref()
            .map_or_else(|| "Untitled.do".into(), file_name)
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.text != self.saved
    }

    pub(crate) fn outline(&self) -> impl Iterator<Item = (&str, usize)> {
        text::outline(&self.text)
            .into_iter()
            .map(|heading| (heading.label, heading.character))
    }

    pub(crate) fn jump_to(&mut self, character: usize) {
        self.select(character..character);
    }

    pub(crate) fn position(&self) -> (usize, usize) {
        text::cursor_position(&self.text, self.cursor.primary.index)
    }

    fn select(&mut self, characters: Range<usize>) {
        self.cursor =
            CCursorRange::two(CCursor::new(characters.start), CCursor::new(characters.end));
        self.reveal_cursor = true;
    }

    fn selection(&self) -> Range<usize> {
        let [start, end] = self.cursor.sorted();
        text::byte_index(&self.text, start.index)..text::byte_index(&self.text, end.index)
    }

    fn undo_state(&self) -> (CCursorRange, String) {
        (self.cursor, self.text.clone())
    }
}

pub(crate) struct Editor {
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: usize,
    pub(crate) status: String,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tabs: vec![Tab::default()],
            active: 0,
            next_tab_id: 1,
            status: String::new(),
        }
    }
}

impl Editor {
    pub(crate) fn active(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub(crate) fn active_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    pub(crate) fn active_path(&self) -> Option<&Path> {
        self.active().path.as_deref()
    }

    pub(crate) fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub(crate) fn switch_to(&mut self, index: usize) {
        self.active = index;
        self.status.clear();
    }

    pub(crate) fn new_file(&mut self) {
        self.push_tab(Tab {
            reveal_cursor: true,
            ..Tab::default()
        });
    }

    fn push_tab(&mut self, mut tab: Tab) {
        tab.id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(tab);
        self.switch_to(self.tabs.len() - 1);
    }

    pub(crate) fn close_tab(&mut self, index: usize, discard_changes: bool) -> bool {
        if self.tabs[index].is_dirty() && !discard_changes {
            return false;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.new_file();
        } else if index < self.active {
            self.active -= 1;
        } else if index == self.active {
            self.switch_to(index.min(self.tabs.len() - 1));
            self.active_mut().reveal_cursor = true;
        }
        true
    }

    pub(crate) fn pick(&mut self, shell: &mut Shell) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("do-files", &["do", "ado"])
            .add_filter("all files", &["*"]);
        if let Ok(directory) = shell.working_directory() {
            dialog = dialog.set_directory(directory);
        }
        if let Some(path) = dialog.pick_file() {
            self.open(&path, shell);
        }
    }

    pub(crate) fn open(&mut self, path: &Path, shell: &mut Shell) {
        if let Err(error) = self.open_file(path) {
            self.report_error(format!("cannot open {}: {error}", path.display()), shell);
        }
    }

    fn open_file(&mut self, path: &Path) -> io::Result<()> {
        let path = fs::canonicalize(path)?;
        if let Some(index) = self.tab_for(&path) {
            self.switch_to(index);
            return Ok(());
        }
        let text = fs::read_to_string(&path)?;
        self.push_tab(Tab {
            saved: text.clone(),
            path: Some(path),
            text,
            reveal_cursor: true,
            ..Tab::default()
        });
        Ok(())
    }

    pub(crate) fn save(&mut self, shell: &mut Shell) {
        self.save_tab(self.active, shell);
    }

    pub(crate) fn save_tab(&mut self, index: usize, shell: &mut Shell) {
        if let Some(path) = self.tabs[index].path.clone() {
            self.write_file(index, &path, shell);
        } else {
            self.save_tab_as(index, shell);
        }
    }

    pub(crate) fn save_as(&mut self, shell: &mut Shell) {
        self.save_tab_as(self.active, shell);
    }

    fn save_tab_as(&mut self, index: usize, shell: &mut Shell) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("do-files", &["do"])
            .set_file_name(self.tabs[index].file_name());
        if let Ok(directory) = shell.working_directory() {
            dialog = dialog.set_directory(directory);
        }
        if let Some(path) = dialog.save_file() {
            self.write_file(index, &path, shell);
        }
    }

    fn write_file(&mut self, index: usize, path: &Path, shell: &mut Shell) {
        match self.save_file(index, path) {
            Ok(()) => self.status = format!("Saved {}", path.display()),
            Err(error) => {
                self.report_error(format!("cannot save {}: {error}", path.display()), shell);
            }
        }
    }

    fn save_file(&mut self, index: usize, path: &Path) -> io::Result<()> {
        let path = if path.exists() {
            fs::canonicalize(path)?
        } else {
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty());
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?;
            fs::canonicalize(parent.unwrap_or_else(|| Path::new(".")))?.join(name)
        };
        if self
            .tab_for(&path)
            .is_some_and(|open_index| open_index != index)
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "file is open in another tab",
            ));
        }
        let tab = &mut self.tabs[index];
        fs::write(&path, &tab.text)?;
        tab.path = Some(path);
        tab.saved.clone_from(&tab.text);
        Ok(())
    }

    fn tab_for(&self, path: &Path) -> Option<usize> {
        self.tabs
            .iter()
            .position(|tab| tab.path.as_deref() == Some(path))
    }

    fn report_error(&mut self, message: String, shell: &mut Shell) {
        shell.report_error(&message);
        self.status = message;
    }

    pub(crate) fn run_selection(&mut self, shell: &mut Shell) {
        let tab = self.active();
        let code = text::selected_or_current_line(&tab.text, tab.selection());
        shell.run_do("selection", code);
        self.status = shell.last_error.clone().unwrap_or_default();
    }

    pub(crate) fn run_file(&mut self, shell: &mut Shell) {
        let tab = self.active();
        let path = tab
            .path
            .as_ref()
            .map_or_else(|| "editor".into(), |path| path.to_string_lossy());
        shell.run_do(&path, &tab.text);
        self.status = shell.last_error.clone().unwrap_or_default();
    }

    pub(crate) fn toggle_comment(&mut self, ctx: &egui::Context) {
        let tab = self.active();
        let (updated, selection) = text::toggle_comments(&tab.text, tab.selection());
        self.edit(ctx, updated, selection);
    }

    pub(crate) fn find_next(&mut self, query: &str) -> bool {
        let tab = self.active_mut();
        let Some(found) = text::find_next(&tab.text, query, tab.selection().end) else {
            return false;
        };
        tab.select(text::character_range(&tab.text, found));
        true
    }

    pub(crate) fn replace(&mut self, ctx: &egui::Context, query: &str, replacement: &str) -> bool {
        let tab = self.active();
        let Some((updated, selection)) =
            replace_match(&tab.text, tab.selection(), query, replacement)
        else {
            return false;
        };
        self.edit(ctx, updated, selection);
        true
    }

    pub(crate) fn replace_all(
        &mut self,
        ctx: &egui::Context,
        query: &str,
        replacement: &str,
    ) -> usize {
        let tab = self.active();
        let Some((updated, count)) = text::replace_all(&tab.text, query, replacement) else {
            return 0;
        };
        self.edit(ctx, updated, 0..0);
        count
    }

    fn edit(&mut self, ctx: &egui::Context, updated: String, selection: Range<usize>) {
        let id = self.widget_id(ctx);
        let tab = self.active_mut();
        if updated != tab.text {
            let mut state = TextEditState::load(ctx, id).unwrap_or_default();
            let mut undoer = state.undoer();
            undoer.add_undo(&tab.undo_state());
            tab.text = updated;
            tab.select(text::character_range(&tab.text, selection));
            let revised = tab.undo_state();
            undoer.feed_state(ctx.input(|input| input.time), &revised);
            undoer.add_undo(&revised);
            state.set_undoer(undoer);
            state.store(ctx, id);
        } else if selection != tab.selection() {
            tab.select(text::character_range(&tab.text, selection));
        }
    }

    pub(crate) fn undo_or_redo(&mut self, ctx: &egui::Context, redo: bool) {
        let id = self.widget_id(ctx);
        let Some(mut state) = TextEditState::load(ctx, id) else {
            return;
        };
        let tab = self.active_mut();
        let current = tab.undo_state();
        let mut undoer = state.undoer();
        let revised = if redo {
            undoer.redo(&current)
        } else {
            undoer.undo(&current)
        };
        if let Some((cursor, text)) = revised.cloned() {
            tab.text = text;
            tab.cursor = cursor;
            tab.reveal_cursor = true;
            state.set_undoer(undoer);
            state.store(ctx, id);
        }
    }

    fn widget_id(&self, ctx: &egui::Context) -> egui::Id {
        egui::Id::new(("dofile_code", ctx.viewport_id(), self.active().id))
    }
}

fn replace_match(
    text: &str,
    selection: Range<usize>,
    query: &str,
    replacement: &str,
) -> Option<(String, Range<usize>)> {
    if query.is_empty() {
        return None;
    }
    let matched = if &text[selection.clone()] == query {
        selection
    } else {
        text::find_next(text, query, selection.end)?
    };
    let start = matched.start;
    let mut updated = text.to_owned();
    updated.replace_range(matched, replacement);
    let end = start + replacement.len();
    Some((updated, end..end))
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn workspace_files(directory: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("do"))
            && path.is_file()
        {
            files.push(path);
        }
    }
    files.sort_unstable();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("opendo-editor-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn closes_a_clean_tab() {
        let mut editor = Editor::default();
        editor.active_mut().text = "display 1".into();
        editor.new_file();

        assert!(editor.close_tab(1, false));
        assert_eq!(editor.tabs().len(), 1);
        assert_eq!(editor.active().text, "display 1");
    }

    #[test]
    fn closing_the_active_tab_selects_the_right_then_left_neighbour() {
        let mut editor = Editor::default();
        editor.new_file();
        editor.new_file();
        editor.active_mut().text = "display 3".into();
        editor.switch_to(1);

        assert!(editor.close_tab(1, false));
        assert_eq!(editor.active_index(), 1);
        assert_eq!(editor.active().text, "display 3");
        assert!(editor.close_tab(1, true));
        assert_eq!(editor.active_index(), 0);
    }

    #[test]
    fn closing_non_active_tabs_preserves_the_active_tab_and_its_widget_state() {
        let mut editor = Editor::default();
        editor.new_file();
        editor.active_mut().text = "display 2".into();
        editor.new_file();
        editor.switch_to(1);
        let ctx = egui::Context::default();
        let active_id = editor.widget_id(&ctx);

        assert!(editor.close_tab(2, false));
        assert_eq!(editor.active_index(), 1);
        assert!(editor.close_tab(0, false));
        assert_eq!(editor.active_index(), 0);
        assert_eq!(editor.active().text, "display 2");
        assert_eq!(editor.widget_id(&ctx), active_id);
    }

    #[test]
    fn closing_the_last_tab_leaves_a_fresh_untitled_tab() {
        let mut editor = Editor::default();
        editor.active_mut().path = Some("old.do".into());
        editor.active_mut().text = "display 1".into();
        editor.active_mut().saved = "display 1".into();
        let old_id = editor.active().id;

        assert!(editor.close_tab(0, false));
        assert_eq!(editor.tabs().len(), 1);
        assert_eq!(editor.active_index(), 0);
        assert!(editor.active_path().is_none());
        assert!(editor.active().text.is_empty());
        assert!(!editor.active().is_dirty());
        assert_ne!(editor.active().id, old_id);
    }

    #[test]
    fn closing_a_dirty_tab_requires_confirmation() {
        let mut editor = Editor::default();
        editor.active_mut().text = "display 1".into();
        editor.new_file();

        assert!(!editor.close_tab(0, false));
        assert_eq!(editor.tabs().len(), 2);
        assert_eq!(editor.active_index(), 1);
        assert_eq!(editor.tabs()[0].text, "display 1");

        assert!(editor.close_tab(0, true));
        assert_eq!(editor.tabs().len(), 1);
        assert_eq!(editor.active_index(), 0);
        assert!(editor.active().text.is_empty());
    }

    #[test]
    fn open_failure_is_echoed_to_results() {
        let mut shell = Shell::default();
        let mut editor = Editor::default();
        editor.open(Path::new("/no/such/file.do"), &mut shell);
        assert!(shell.results.contains("cannot open /no/such/file.do"));
        assert_eq!(shell.last_error, Some(editor.status));
    }

    #[test]
    fn run_selection_records_only_the_selected_command() {
        let mut shell = Shell::default();
        let mut editor = Editor::default();
        editor.active_mut().text = "display 1\ndisplay 2\ndisplay 3".into();
        editor.active_mut().select(10..19);

        editor.run_selection(&mut shell);

        assert_eq!(shell.history.len(), 1);
        assert_eq!(shell.history[0].command, "display 2");
        assert_eq!(shell.history[0].rc, 0);
        assert!(shell.results.contains(". display 2\n2\n"));
    }

    #[test]
    fn tabs_keep_unsaved_edits_and_compare_against_last_save() {
        let directory = test_directory("tabs");
        let path = directory.join("first.do");
        fs::write(&path, "display 1").unwrap();
        let mut editor = Editor::default();
        editor.open_file(&path).unwrap();
        let first = editor.active_index();
        assert!(!editor.active().is_dirty());
        editor.active_mut().text = "display 2".into();
        assert!(editor.active().is_dirty());

        editor.new_file();
        assert!(!editor.active().is_dirty());
        assert!(editor.save_file(editor.active_index(), &path).is_err());
        editor.active_mut().text = "display 3".into();
        assert!(editor.active().is_dirty());
        editor.open_file(&path).unwrap();
        assert_eq!(editor.active_index(), first);
        assert_eq!(editor.active().text, "display 2");
        assert_eq!(editor.tabs().len(), 3);

        editor.save_file(first, &path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "display 2");
        assert!(!editor.active().is_dirty());
        editor.active_mut().text = "display 1".into();
        assert!(editor.active().is_dirty());
        editor.active_mut().text = "display 2".into();
        assert!(!editor.active().is_dirty());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn workspace_lists_sorted_do_files_from_the_shared_cd() {
        let directory = test_directory("workspace");
        fs::write(directory.join("z.DO"), "").unwrap();
        fs::write(directory.join("a.do"), "").unwrap();
        fs::write(directory.join("skip.ado"), "").unwrap();
        fs::create_dir(directory.join("folder.do")).unwrap();
        fs::write(directory.join("folder.do/nested.do"), "").unwrap();
        let mut shell = Shell::default();
        shell.run(&format!("cd \"{}\"", directory.display()));
        let working_directory = shell.working_directory().unwrap();
        let files = workspace_files(&working_directory).unwrap();
        assert_eq!(
            files,
            [
                working_directory.join("a.do"),
                working_directory.join("z.DO")
            ]
        );
        assert!(workspace_files(&working_directory.join("missing")).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn editor_actions_share_per_tab_undo_history() {
        let ctx = egui::Context::default();
        let mut editor = Editor::default();
        editor.active_mut().text = "display 1".into();
        editor.toggle_comment(&ctx);
        assert_eq!(editor.active().text, "// display 1");
        assert!(editor.replace(&ctx, "1", "2"));
        assert_eq!(editor.active().text, "// display 2");

        editor.new_file();
        editor.undo_or_redo(&ctx, false);
        assert!(editor.active().text.is_empty());
        editor.switch_to(0);
        editor.undo_or_redo(&ctx, false);
        assert_eq!(editor.active().text, "// display 1");
        editor.undo_or_redo(&ctx, false);
        assert_eq!(editor.active().text, "display 1");
        editor.undo_or_redo(&ctx, true);
        assert_eq!(editor.active().text, "// display 1");
        assert!(editor.replace(&ctx, "1", "3"));
        editor.undo_or_redo(&ctx, true);
        assert_eq!(editor.active().text, "// display 3");
    }

    #[test]
    fn replace_prefers_selection_and_keeps_unicode_cursor_on_a_character_boundary() {
        assert_eq!(
            replace_match("é é", 3..5, "é", "🌱"),
            Some(("é 🌱".into(), 7..7))
        );
        assert_eq!(
            replace_match("a a", 1..1, "a", ""),
            Some(("a ".into(), 2..2))
        );
        assert_eq!(replace_match("a", 0..0, "", "b"), None);
    }
}
