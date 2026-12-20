//! The user's own tabs of the Start launcher: groups of apps beside "All apps", with folders inside them, and the folders the
//! user made in "All apps" itself. This file is the model alone (what a tab holds, what a drop or a menu choice does to it, how it
//! is written down); `ui::start_panel` draws it.
//!
//! An app is named by what the Start menu opens for it (the path of its shortcut or exe, or `shell:AppsFolder\<id>`), the same
//! string the pins of `apps.rs` keep, so a tab survives a reload of the app list and an app that was uninstalled simply does not
//! show until it is back.
//!
//! Kept in `%APPDATA%\topbar-start-tabs.txt`, plain text, one line each, the fields divided by tabs:
//!
//! ```text
//! seen
//! all     folder:Utilities|C:\..\Calculator.lnk|C:\..\Clock.lnk
//! tab     Work    C:\..\Outlook.lnk       folder:Documents|C:\..\Word.lnk|C:\..\Excel.lnk
//! ```
//!
//! `seen`: the "Make it yours" card was dismissed. `all`: the folders of "All apps" (its loose apps are the machine's list).
//! `tab`: a tab's name and what it holds, in order. A line that starts with anything else is skipped, so a later version can add
//! its own.

use std::path::PathBuf;

use crate::categories;

/// The longest name of a tab or a folder, in characters (the design's `slice(0, 24)`).
pub const NAME_MAX: usize = 24;

const FILE: &str = "topbar-start-tabs.txt";
const FOLDER: &str = "folder:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub apps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    App(String),
    Folder(Folder),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub name: String,
    pub items: Vec<Item>,
    /// An automatic category tab: the slug of its category (`categories::Cat::slug`). Its apps are filled in from the app list
    /// and the category rules; the user still renames, reorders, deletes it or edits which apps it shows like any other tab.
    pub auto: Option<String>,
}

/// Which list a folder lives in: "All apps" or the user's tab number `n`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    All,
    Tab(usize),
}

/// What an app is dropped on inside a list: another app (the two become a folder) or the folder in slot `n` of that list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Onto<'a> {
    App(&'a str),
    Folder(usize),
}

#[derive(Default)]
pub struct Tabs {
    /// The folders of "All apps", in the order they were made. Only folders: an app outside them is wherever the app list has it.
    pub all: Vec<Item>,
    pub tabs: Vec<Tab>,
    /// The onboarding card was dismissed with "Got it".
    pub seen: bool,
    /// Apps the user took out of an automatic category tab (`(slug, app path)`): the automatic fill respects that and does not
    /// put them back.
    pub skipped: Vec<(String, String)>,
    /// Category slugs whose automatic tab the user deleted: not made again until restored (the "+" chip's menu).
    pub hidden_cats: Vec<String>,
    /// Where every change is written; `None` keeps the tabs in memory only (the demo data, the tests).
    file: Option<PathBuf>,
}

/// Two names of the same app: paths differ in case between the app list and what was written down.
fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// A name as it is kept: no control characters and no `|` (they divide the fields of the file), trimmed, at most [`NAME_MAX`] long.
fn clean(name: &str) -> String {
    let flat: String = name.chars().map(|c| if c.is_control() || c == '|' { ' ' } else { c }).collect();
    flat.trim().chars().take(NAME_MAX).collect::<String>().trim_end().to_string()
}

/// A list without the app, wherever it was (loose or in a folder); a folder left empty goes with it.
fn strip(items: &mut Vec<Item>, app: &str) {
    for it in items.iter_mut() {
        if let Item::Folder(f) = it {
            f.apps.retain(|a| !same(a, app));
        }
    }
    items.retain(|it| match it {
        Item::App(a) => !same(a, app),
        Item::Folder(f) => !f.apps.is_empty(),
    });
}

fn holds(items: &[Item], app: &str) -> bool {
    items.iter().any(|it| match it {
        Item::App(a) => same(a, app),
        Item::Folder(f) => f.apps.iter().any(|a| same(a, app)),
    })
}

impl Tabs {
    /// Tabs that live in memory only.
    #[must_use]
    pub fn memory() -> Self {
        Self::default()
    }

    /// The user's tabs, as they were left.
    #[must_use]
    pub fn load() -> Self {
        Self::at(crate::appdata_file(FILE))
    }

    /// The tabs kept in `file` (none yet when it is not there); every change is written back to it.
    #[must_use]
    pub fn at(file: PathBuf) -> Self {
        let mut t = Self::parse(&std::fs::read_to_string(&file).unwrap_or_default());
        t.file = Some(file);
        t
    }

    #[must_use]
    pub fn parse(text: &str) -> Self {
        let item = |s: &str| match s.strip_prefix(FOLDER) {
            Some(rest) => {
                let mut parts = rest.split('|');
                let name = clean(parts.next().unwrap_or_default());
                let apps: Vec<String> = parts.filter(|a| !a.is_empty()).map(str::to_string).collect();
                (!apps.is_empty()).then_some(Item::Folder(Folder { name, apps }))
            }
            None => (!s.is_empty()).then(|| Item::App(s.to_string())),
        };
        let mut t = Self::default();
        for line in text.lines() {
            let mut fields = line.split('\t');
            match fields.next() {
                Some("seen") => t.seen = true,
                Some("all") => t.all.extend(fields.filter_map(item).filter(|i| matches!(i, Item::Folder(_)))),
                Some("tab") => {
                    let name = clean(fields.next().unwrap_or_default());
                    if !name.is_empty() {
                        t.tabs.push(Tab { name, items: fields.filter_map(item).collect(), auto: None });
                    }
                }
                Some("cat") => {
                    let slug = fields.next().unwrap_or_default().trim().to_lowercase();
                    let name = clean(fields.next().unwrap_or_default());
                    if !name.is_empty() && !slug.is_empty() {
                        t.tabs.push(Tab { name, items: fields.filter_map(item).collect(), auto: Some(slug) });
                    }
                }
                Some("skip") => {
                    let slug = fields.next().unwrap_or_default().trim().to_lowercase();
                    let app = fields.next().unwrap_or_default();
                    if !slug.is_empty() && !app.is_empty() {
                        t.skipped.push((slug, app.to_string()));
                    }
                }
                Some("nohide") => {
                    let slug = fields.next().unwrap_or_default().trim().to_lowercase();
                    if !slug.is_empty() && !t.hidden_cats.contains(&slug) {
                        t.hidden_cats.push(slug);
                    }
                }
                _ => {}
            }
        }
        t
    }

    /// The file's text for these tabs.
    #[must_use]
    pub fn text(&self) -> String {
        let item = |it: &Item| match it {
            Item::App(a) => a.clone(),
            Item::Folder(f) => format!("{FOLDER}{}|{}", f.name, f.apps.join("|")),
        };
        let mut out = String::new();
        if self.seen {
            out.push_str("seen\n");
        }
        if !self.all.is_empty() {
            out.push_str("all");
            self.all.iter().for_each(|it| out.push_str(&format!("\t{}", item(it))));
            out.push('\n');
        }
        for t in &self.tabs {
            match &t.auto {
                Some(slug) => out.push_str(&format!("cat\t{slug}\t{}", t.name)),
                None => out.push_str(&format!("tab\t{}", t.name)),
            }
            t.items.iter().for_each(|it| out.push_str(&format!("\t{}", item(it))));
            out.push('\n');
        }
        for (slug, app) in &self.skipped {
            out.push_str(&format!("skip\t{slug}\t{app}\n"));
        }
        for slug in &self.hidden_cats {
            out.push_str(&format!("nohide\t{slug}\n"));
        }
        out
    }

    /// Writes the tabs down after a change. A write that fails is not reported: the tabs stay as they are until the bar closes.
    fn changed(&self) {
        if let Some(f) = &self.file {
            let _ = std::fs::write(f, self.text());
        }
    }

    // ---- the onboarding card ----

    /// "Got it": the card is not shown again.
    pub fn set_seen(&mut self) {
        if !self.seen {
            self.seen = true;
            self.changed();
        }
    }

    // ---- tabs ----

    /// A new tab at the end, and its number; `None` for a name that is empty once cleaned.
    pub fn add_tab(&mut self, name: &str) -> Option<usize> {
        let name = clean(name);
        if name.is_empty() {
            return None;
        }
        self.tabs.push(Tab { name, items: Vec::new(), auto: None });
        self.changed();
        Some(self.tabs.len() - 1)
    }

    /// Renames a tab; an empty name leaves it as it was (false).
    pub fn rename_tab(&mut self, i: usize, name: &str) -> bool {
        let name = clean(name);
        let Some(t) = self.tabs.get_mut(i).filter(|_| !name.is_empty()) else { return false };
        t.name = name;
        self.changed();
        true
    }

    /// Moves a tab one place left (`dir < 0`) or right; its new number, or `None` at the end of the row.
    pub fn move_tab(&mut self, i: usize, dir: isize) -> Option<usize> {
        let j = i.checked_add_signed(dir.signum()).filter(|&j| j < self.tabs.len() && i < self.tabs.len())?;
        self.tabs.swap(i, j);
        self.changed();
        Some(j)
    }

    /// Deletes a tab and hands it back, for the toast's Undo.
    pub fn delete_tab(&mut self, i: usize) -> Option<Tab> {
        if i >= self.tabs.len() {
            return None;
        }
        let gone = self.tabs.remove(i);
        // a deleted automatic category stays deleted until restored from the "+" chip's menu
        if let Some(slug) = &gone.auto
            && !self.hidden_cats.contains(slug)
        {
            self.hidden_cats.push(slug.clone());
        }
        self.changed();
        Some(gone)
    }

    /// Undo of [`Tabs::delete_tab`]: the tab back where it was (at the end when the row has got shorter since).
    pub fn restore_tab(&mut self, i: usize, tab: Tab) -> usize {
        if let Some(slug) = &tab.auto {
            self.hidden_cats.retain(|s| s != slug);
        }
        let at = i.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.changed();
        at
    }

    /// Brings a deleted automatic category back (the next [`Tabs::sync_categories`] fills it).
    pub fn restore_category(&mut self, slug: &str) -> bool {
        let before = self.hidden_cats.len();
        self.hidden_cats.retain(|s| !s.eq_ignore_ascii_case(slug));
        let changed = self.hidden_cats.len() != before;
        if changed {
            self.changed();
        }
        changed
    }

    /// The automatic category tabs: one per category that has apps, in the order of `categories::ALL`. New apps are added to
    /// their category tab, apps that are gone are dropped, apps the user took out stay out ([`Tabs::skipped`]), and a category
    /// the user deleted stays deleted ([`Tabs::hidden_cats`]). Names, order and the user's own folders and apps in the tabs stay
    /// as the user left them. Returns true when the tabs changed.
    pub fn sync_categories(&mut self, apps: &[(String, String)]) -> bool {
        let mut changed = false;
        let classified: Vec<usize> = apps.iter().map(|(name, path)| {
            categories::ALL.iter().position(|c| *c == categories::of(name, path)).unwrap_or(categories::ALL.len() - 1)
        }).collect();
        for (ci, cat) in categories::ALL.iter().enumerate() {
            let slug = cat.slug();
            if self.hidden_cats.iter().any(|s| s.eq_ignore_ascii_case(slug)) {
                continue;
            }
            let skipped = |app: &str| self.skipped.iter().any(|(s, a)| s.eq_ignore_ascii_case(slug) && same(a, app));
            let want: Vec<&String> = apps.iter().enumerate().filter(|&(i, (_, path))| classified[i] == ci && !skipped(path)).map(|(_, (_, path))| path).collect();
            let existing = self.tabs.iter().position(|t| t.auto.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(slug)));
            match existing {
                Some(ti) => {
                    let tab = &mut self.tabs[ti];
                    // apps that are gone from the machine leave the tab; installed apps the user added by hand stay
                    let before = tab.items.len();
                    let items = std::mem::take(&mut tab.items);
                    let mut kept = Vec::with_capacity(items.len());
                    for it in items {
                        match it {
                            Item::App(a) if !apps.iter().any(|(_, p)| same(p, &a)) => changed = true,
                            other => kept.push(other),
                        }
                    }
                    tab.items = kept;
                    let _ = before;
                    for app in want {
                        if !holds(&tab.items, app) {
                            tab.items.push(Item::App(app.clone()));
                            changed = true;
                        }
                    }
                }
                None if !want.is_empty() => {
                    self.tabs.push(Tab { name: cat.title().to_string(), items: want.into_iter().map(|a| Item::App(a.clone())).collect(), auto: Some(slug.to_string()) });
                    changed = true;
                }
                None => {}
            }
        }
        if changed {
            self.changed();
        }
        changed
    }

    /// The tab shows the app, loose or in one of its folders.
    #[must_use]
    pub fn has(&self, i: usize, app: &str) -> bool {
        self.tabs.get(i).is_some_and(|t| holds(&t.items, app))
    }

    /// How many apps a tab holds, those in its folders too.
    #[must_use]
    pub fn count(&self, i: usize) -> usize {
        self.tabs.get(i).map_or(0, |t| t.items.iter().map(|it| if let Item::Folder(f) = it { f.apps.len() } else { 1 }).sum())
    }

    /// Adds an app at the end of a tab (a drop on its chip, a tick in the picker). False when it is there already.
    pub fn add_app(&mut self, i: usize, app: &str) -> bool {
        let Some(t) = self.tabs.get_mut(i).filter(|t| !holds(&t.items, app)) else { return false };
        let auto = t.auto.clone();
        t.items.push(Item::App(app.to_string()));
        if let Some(slug) = auto {
            // added to an automatic category by hand: the automatic fill must keep it there
            self.skipped.retain(|(s, a)| !(s.eq_ignore_ascii_case(&slug) && same(a, app)));
        }
        self.changed();
        true
    }

    /// Takes an app out of a tab, wherever in it it was.
    pub fn remove_app(&mut self, i: usize, app: &str) {
        let Some(t) = self.tabs.get_mut(i) else { return };
        strip(&mut t.items, app);
        if let Some(slug) = t.auto.clone()
            && !self.skipped.iter().any(|(s, a)| s.eq_ignore_ascii_case(&slug) && same(a, app))
        {
            // taken out of an automatic category by hand: the automatic fill must not put it back
            self.skipped.push((slug, app.to_string()));
        }
        self.changed();
    }

    /// The picker's tick and the menu's "Show in tabs": in if it was out, out if it was in. True = it is in now.
    pub fn toggle_app(&mut self, i: usize, app: &str) -> bool {
        if self.has(i, app) {
            self.remove_app(i, app);
            false
        } else {
            self.add_app(i, app)
        }
    }

    // ---- folders ----

    fn list_mut(&mut self, p: Place) -> Option<&mut Vec<Item>> {
        match p {
            Place::All => Some(&mut self.all),
            Place::Tab(i) => self.tabs.get_mut(i).map(|t| &mut t.items),
        }
    }

    /// The folder in slot `slot` of a list.
    #[cfg(test)]
    fn folder(&self, p: Place, slot: usize) -> Option<&Folder> {
        let list = match p {
            Place::All => &self.all,
            Place::Tab(i) => &self.tabs.get(i)?.items,
        };
        match list.get(slot)? {
            Item::Folder(f) => Some(f),
            Item::App(_) => None,
        }
    }

    /// An app dropped on another app or on a folder of the same list (also the menu's "Move to folder"). On an app: the two
    /// become a folder called `new_name` where the app it was dropped on stood. On a folder: the app joins it. The slot of the
    /// folder, `None` when nothing changed (dropped on itself, a slot that is no folder).
    pub fn merge(&mut self, p: Place, onto: Onto<'_>, app: &str, new_name: &str) -> Option<usize> {
        let implicit = p == Place::All;
        let items = self.list_mut(p)?;
        let slot = match onto {
            Onto::App(target) => {
                if same(target, app) {
                    return None;
                }
                strip(items, app);
                let made = Item::Folder(Folder { name: clean(new_name), apps: vec![target.to_string(), app.to_string()] });
                if implicit {
                    // the loose apps of "All apps" are not in the list: the folder is simply one more
                    strip(items, target);
                    items.push(made);
                    items.len() - 1
                } else {
                    let i = items.iter().position(|it| matches!(it, Item::App(a) if same(a, target)))?;
                    items[i] = made;
                    i
                }
            }
            Onto::Folder(slot) => {
                let Some(Item::Folder(f)) = items.get(slot) else { return None };
                if f.apps.iter().any(|a| same(a, app)) {
                    return None;
                }
                // The app leaves where it was (its loose place, or another folder, which goes when this was its last app) and
                // joins the folder; what went from before the folder moves the folder's slot up.
                let mut before = 0;
                let mut kept = Vec::with_capacity(items.len());
                for (k, mut it) in std::mem::take(items).into_iter().enumerate() {
                    let keep = match &mut it {
                        Item::Folder(f) if k == slot => {
                            f.apps.push(app.to_string());
                            true
                        }
                        Item::Folder(f) => {
                            f.apps.retain(|a| !same(a, app));
                            !f.apps.is_empty()
                        }
                        Item::App(a) => !same(a, app),
                    };
                    if keep {
                        kept.push(it);
                    } else if k < slot {
                        before += 1;
                    }
                }
                *items = kept;
                slot - before
            }
        };
        self.changed();
        Some(slot)
    }

    /// The menu's "New folder with this app": a folder of one, where the app stood (at the end when it was in another folder).
    pub fn new_folder_with(&mut self, p: Place, app: &str, new_name: &str) -> Option<usize> {
        let implicit = p == Place::All;
        let items = self.list_mut(p)?;
        let made = Item::Folder(Folder { name: clean(new_name), apps: vec![app.to_string()] });
        let slot = match items.iter().position(|it| matches!(it, Item::App(a) if same(a, app))) {
            Some(i) if !implicit => {
                items[i] = made;
                i
            }
            _ => {
                strip(items, app);
                items.push(made);
                items.len() - 1
            }
        };
        self.changed();
        Some(slot)
    }

    /// Takes an app out of a folder: it stands loose after the folder again, and a folder left empty goes. True when the folder
    /// is still there.
    pub fn remove_from_folder(&mut self, p: Place, slot: usize, app: &str) -> bool {
        let implicit = p == Place::All;
        let Some(items) = self.list_mut(p) else { return false };
        let Some(Item::Folder(f)) = items.get_mut(slot) else { return false };
        f.apps.retain(|a| !same(a, app));
        let left = !f.apps.is_empty();
        if !left {
            items.remove(slot);
        }
        if !implicit {
            items.insert(slot + usize::from(left), Item::App(app.to_string()));
        }
        self.changed();
        left
    }

    /// "Unpack folder": its apps stand loose where the folder stood.
    pub fn unpack(&mut self, p: Place, slot: usize) {
        let implicit = p == Place::All;
        let Some(items) = self.list_mut(p) else { return };
        if !matches!(items.get(slot), Some(Item::Folder(_))) {
            return;
        }
        let Item::Folder(f) = items.remove(slot) else { return };
        if !implicit {
            for (k, a) in f.apps.into_iter().enumerate() {
                if !holds(items, &a) {
                    items.insert((slot + k).min(items.len()), Item::App(a));
                }
            }
        }
        self.changed();
    }

    /// Renames a folder; an empty name becomes `fallback` (the design's "Folder").
    pub fn rename_folder(&mut self, p: Place, slot: usize, name: &str, fallback: &str) {
        let name = Some(clean(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| clean(fallback));
        if let Some(Item::Folder(f)) = self.list_mut(p).and_then(|l| l.get_mut(slot)) {
            f.name = name;
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(s: &str) -> Item {
        Item::App(s.into())
    }

    fn folder(name: &str, apps: &[&str]) -> Item {
        Item::Folder(Folder { name: name.into(), apps: apps.iter().map(|a| (*a).to_string()).collect() })
    }

    fn sample() -> Tabs {
        let mut t = Tabs::memory();
        t.tabs.push(Tab { name: "Work".into(), items: vec![app("mail"), folder("Docs", &["word", "excel"]), app("notes")], auto: None });
        t.tabs.push(Tab { name: "Games".into(), items: Vec::new(), auto: None });
        t
    }

    #[test]
    fn tabs_are_written_down_and_read_back_as_they_were() {
        let mut t = sample();
        t.all.push(folder("Utilities", &[r"C:\a b\calc.lnk", r"shell:AppsFolder\Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"]));
        t.seen = true;
        let text = t.text();
        assert_eq!(text.lines().next(), Some("seen"));
        let back = Tabs::parse(&text);
        assert_eq!((back.seen, &back.all, &back.tabs), (true, &t.all, &t.tabs));
        // a file from a later version, a broken line, an empty folder and a nameless tab do no harm
        let odd = Tabs::parse("future\tx\n\ntab\t\tapp\ntab\tA\tfolder:Empty\tone\nall\tloose\tfolder:F|x\n");
        assert!(!odd.seen);
        assert_eq!(odd.tabs, vec![Tab { name: "A".into(), items: vec![app("one")], auto: None }]);
        assert_eq!(odd.all, vec![folder("F", &["x"])], "All apps keeps folders only");
    }

    #[test]
    fn a_game_is_kept_by_its_address_in_a_tab_a_folder_and_after_a_restart() {
        let (cs, aoe) = ("steam://rungameid/730", "steam://rungameid/1466860");
        let file = std::env::temp_dir().join(format!("topbar-tabs-games-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut t = Tabs::at(file.clone());
        let games = t.add_tab("Games").unwrap();
        assert!(t.add_app(games, cs) && t.add_app(games, "mail"));
        assert_eq!(t.new_folder_with(Place::All, aoe, "Strategy"), Some(0));
        assert!(t.has(games, cs) && t.has(games, &cs.to_uppercase()), "the address is the same app in any case");
        // the file has the plain address in it, and a restart reads it back as it was
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("tab\tGames\tsteam://rungameid/730\tmail") && text.contains("folder:Strategy|steam://rungameid/1466860"), "{text}");
        let back = Tabs::at(file.clone());
        assert_eq!((&back.all, &back.tabs), (&t.all, &t.tabs));
        assert!(back.has(games, cs));
        assert_eq!(back.all, vec![folder("Strategy", &[aoe])]);
        // taking it out of its folder
        let mut back = back;
        back.remove_from_folder(Place::All, 0, aoe);
        assert!(back.all.is_empty() && Tabs::at(file.clone()).all.is_empty());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn every_change_is_kept_in_the_file() {
        let file = std::env::temp_dir().join(format!("topbar-tabs-test-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut t = Tabs::at(file.clone());
        assert!(t.tabs.is_empty() && !t.seen, "no file yet: no tabs, the card not dismissed");
        let work = t.add_tab("  Work  ").unwrap();
        assert!(t.add_app(work, "mail") && t.add_app(work, "notes"));
        t.set_seen();
        let again = Tabs::at(file.clone());
        assert!(again.seen, "Got it is remembered");
        assert_eq!(again.tabs, vec![Tab { name: "Work".into(), items: vec![app("mail"), app("notes")], auto: None }]);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_tab_is_made_renamed_moved_and_deleted() {
        let mut t = sample();
        assert_eq!(t.add_tab("   "), None, "a tab needs a name");
        assert_eq!(t.add_tab("A name that is far too long for a chip"), Some(2));
        assert_eq!(t.tabs[2].name.chars().count(), NAME_MAX);
        assert!(t.rename_tab(2, "Study\tnow") && t.tabs[2].name == "Study now", "what divides the file's fields is not kept in a name");
        assert!(!t.rename_tab(2, "") && t.tabs[2].name == "Study now");
        assert_eq!(t.move_tab(2, -1), Some(1));
        assert_eq!(t.tabs.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Work", "Study now", "Games"]);
        assert_eq!(t.move_tab(0, -1), None, "the first tab has nowhere to go on the left");
        assert_eq!(t.move_tab(2, 1), None);
        let gone = t.delete_tab(0).unwrap();
        assert_eq!((gone.name.as_str(), t.tabs.len()), ("Work", 2));
        assert_eq!(t.restore_tab(0, gone), 0, "Undo puts it back where it was");
        assert_eq!(t.tabs[0].items.len(), 3);
        assert!(t.delete_tab(9).is_none());
    }

    #[test]
    fn apps_join_and_leave_a_tab_once() {
        let mut t = sample();
        assert!(t.add_app(1, "chess"));
        assert!(!t.add_app(1, "CHESS"), "the same app under another case of its path is not added twice");
        assert!(t.has(0, "word") && !t.add_app(0, "word"), "an app in a folder of the tab is in the tab");
        assert_eq!(t.count(0), 4);
        assert!(!t.toggle_app(0, "excel") && t.toggle_app(0, "excel"));
        assert_eq!(t.tabs[0].items, vec![app("mail"), folder("Docs", &["word"]), app("notes"), app("excel")]);
        t.remove_app(0, "word");
        assert_eq!(t.tabs[0].items, vec![app("mail"), app("notes"), app("excel")], "a folder left empty goes");
        assert!(!t.add_app(7, "x"), "no such tab");
    }

    #[test]
    fn an_app_dropped_on_an_app_makes_a_folder_and_on_a_folder_joins_it() {
        let mut t = sample();
        // notes on mail: a folder where mail stood
        assert_eq!(t.merge(Place::Tab(0), Onto::App("mail"), "notes", "New folder"), Some(0));
        assert_eq!(t.tabs[0].items, vec![folder("New folder", &["mail", "notes"]), folder("Docs", &["word", "excel"])]);
        assert_eq!(t.merge(Place::Tab(0), Onto::App("x"), "x", "New folder"), None, "an app is not dropped on itself");
        // word out of Docs into the new folder; excel after it: Docs is empty and goes, the slot is still the folder's
        assert_eq!(t.merge(Place::Tab(0), Onto::Folder(0), "word", ""), Some(0));
        assert_eq!(t.merge(Place::Tab(0), Onto::Folder(0), "excel", ""), Some(0));
        assert_eq!(t.tabs[0].items, vec![folder("New folder", &["mail", "notes", "word", "excel"])]);
        assert_eq!(t.merge(Place::Tab(0), Onto::Folder(0), "word", ""), None, "it is there already");
        // a folder that stands after one that empties moves up a slot
        let mut t = sample();
        t.tabs[0].items = vec![folder("A", &["a"]), folder("B", &["b"])];
        assert_eq!(t.merge(Place::Tab(0), Onto::Folder(1), "a", ""), Some(0));
        assert_eq!(t.tabs[0].items, vec![folder("B", &["b", "a"])]);
    }

    #[test]
    fn all_apps_keeps_only_its_folders() {
        let mut t = Tabs::memory();
        assert_eq!(t.merge(Place::All, Onto::App("calc"), "clock", "New folder"), Some(0));
        assert_eq!(t.new_folder_with(Place::All, "paint", "New folder"), Some(1));
        assert_eq!(t.merge(Place::All, Onto::Folder(0), "paint", ""), Some(0), "paint's own folder is empty and goes");
        assert_eq!(t.all, vec![folder("New folder", &["calc", "clock", "paint"])]);
        assert!(t.remove_from_folder(Place::All, 0, "clock"));
        assert_eq!(t.all, vec![folder("New folder", &["calc", "paint"])], "the app is loose again: the app list has it");
        t.unpack(Place::All, 0);
        assert!(t.all.is_empty());
    }

    #[test]
    fn a_folder_is_renamed_emptied_and_unpacked() {
        let mut t = sample();
        t.rename_folder(Place::Tab(0), 1, "  Papers ", "Folder");
        t.rename_folder(Place::Tab(0), 0, "x", "Folder"); // slot 0 is an app: nothing to rename
        assert_eq!(t.folder(Place::Tab(0), 1).map(|f| f.name.as_str()), Some("Papers"));
        t.rename_folder(Place::Tab(0), 1, "", "Folder");
        assert_eq!(t.folder(Place::Tab(0), 1).map(|f| f.name.as_str()), Some("Folder"));
        assert!(t.remove_from_folder(Place::Tab(0), 1, "word"));
        assert_eq!(t.tabs[0].items, vec![app("mail"), folder("Folder", &["excel"]), app("word"), app("notes")]);
        assert!(!t.remove_from_folder(Place::Tab(0), 1, "excel"), "the last app takes the folder with it");
        assert_eq!(t.tabs[0].items, vec![app("mail"), app("excel"), app("word"), app("notes")]);
        assert_eq!(t.new_folder_with(Place::Tab(0), "word", "New folder"), Some(2));
        assert_eq!(t.merge(Place::Tab(0), Onto::Folder(2), "mail", ""), Some(1));
        t.unpack(Place::Tab(0), 1);
        assert_eq!(t.tabs[0].items, vec![app("excel"), app("word"), app("mail"), app("notes")]);
    }
}

#[cfg(test)]
mod category_tests {
    use super::*;

    fn apps() -> Vec<(String, String)> {
        vec![
            ("Google Chrome".into(), r"C:\sm\Google Chrome.lnk".into()),
            ("Steam".into(), r"C:\sm\Steam.lnk".into()),
            ("AIMP".into(), r"C:\sm\AIMP.lnk".into()),
            ("Qwertyuiop".into(), r"C:\tools\qwertyuiop.exe".into()),
        ]
    }

    fn auto_slugs(t: &Tabs) -> Vec<String> {
        t.tabs.iter().filter_map(|x| x.auto.clone()).collect()
    }

    #[test]
    fn automatic_categories_fill_themselves_from_the_app_list_in_order() {
        let mut t = Tabs::memory();
        let mut list = apps();
        list.push(("Playnite".into(), r"C:\sm\Playnite.lnk".into()));
        assert!(t.sync_categories(&list));
        assert_eq!(auto_slugs(&t), ["internet", "media", "games", "other"]);
        fn tab<'a>(t: &'a Tabs, slug: &str) -> &'a Tab {
            t.tabs.iter().find(|x| x.auto.as_deref() == Some(slug)).unwrap()
        }
        assert_eq!(tab(&t, "internet").items, vec![Item::App(r"C:\sm\Google Chrome.lnk".into())]);
        assert_eq!(tab(&t, "media").items, vec![Item::App(r"C:\sm\AIMP.lnk".into())]);
        assert_eq!(tab(&t, "games").items.len(), 2);
        assert_eq!(tab(&t, "other").items, vec![Item::App(r"C:\tools\qwertyuiop.exe".into())]);
        // nothing new: no change
        assert!(!t.sync_categories(&list));
        // an app installed later joins its category tab, apps are kept where they were
        list.push(("Telegram".into(), r"C:\sm\Telegram.lnk".into()));
        assert!(t.sync_categories(&list));
        assert_eq!(tab(&t, "internet").items.len(), 2);
        // an app taken out by the user stays out; a tab deleted by the user is not made again
        let gi = t.tabs.iter().position(|x| x.auto.as_deref() == Some("games")).unwrap();
        let steam = t.tabs[gi].items.iter().find(|it| matches!(it, Item::App(a) if a.ends_with("Steam.lnk"))).cloned().unwrap();
        let Item::App(steam_path) = steam else { unreachable!() };
        t.remove_app(gi, &steam_path);
        assert!(!t.sync_categories(&list), "the automatic fill respects the removal");
        let gone = t.delete_tab(gi).unwrap();
        assert!(t.hidden_cats.contains(&"games".to_string()));
        list.push(("Another Game".into(), r"E:\Steam\steamapps\common\AnotherGame\game.exe".into()));
        assert!(!t.sync_categories(&list), "the deleted category is not made again for a new game");
        assert!(!auto_slugs(&t).contains(&"games".to_string()), "a deleted category stays deleted");
        // the user can bring it back; the removed app stays skipped, a new one arrives
        assert!(t.restore_category("games"));
        assert!(t.sync_categories(&list));
        let gi = t.tabs.iter().position(|x| x.auto.as_deref() == Some("games")).unwrap();
        let games: Vec<&str> = t.tabs[gi].items.iter().filter_map(|it| if let Item::App(a) = it { Some(a.as_str()) } else { None }).collect();
        assert!(games.iter().any(|a| a.ends_with("Playnite.lnk")) && games.iter().any(|a| a.ends_with(r"AnotherGame\game.exe")));
        assert!(!games.iter().any(|a| a.ends_with("Steam.lnk")), "the skipped app is not put back");
        // the category tabs, their skips and hidden list are written down and read back
        let again = Tabs::parse(&t.text());
        assert_eq!(again.tabs, t.tabs);
        assert_eq!(again.skipped, t.skipped);
        assert_eq!(again.hidden_cats, t.hidden_cats);
        let _ = gone;
    }
}
