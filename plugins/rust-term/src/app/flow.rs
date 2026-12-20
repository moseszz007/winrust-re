//! The commands of a pane as the block view shows them. The terminal below knows the screen and the marks the shell integration wrote
//! (`vt::blocks`: where each prompt, input and output began and ended); this keeps what the screen cannot tell, per block: the command
//! as it was sent from the composer, the folder and branch it ran in, the time, whether Ctrl+C was pressed, the guess for a mistyped
//! command. `rows` puts the two together into what is shown, and leaves out everything the shell printed between its prompt and the
//! start of the output (the prompt and the echoed command).
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

use winrust_common::tf;
use winrust_ui::widgets::scroll_model::Scroll;

use super::backend::Backend;
use super::suggest;
use crate::vt::blocks::Blocks;
use crate::vt::grid::Cell;
use crate::vt::term::Term;

/// A block of more lines than this is shown cut to [`COLLAPSED`] lines (the design's `LIM + 4`), with a button for the rest.
pub const COLLAPSE_AT: usize = 18;
pub const COLLAPSED: usize = 14;

/// What the pane keeps of a block, by the line its prompt was on.
#[derive(Clone, Debug, Default)]
pub struct Meta {
    pub command: String,
    /// The folder (as the shell wrote it) and the branch it was on when the command started.
    pub cwd: String,
    pub branch: Option<String>,
    /// The time of day it started, `17:22`.
    pub at: String,
    /// The long output is shown whole.
    pub open: bool,
    /// Ctrl+C was pressed while it ran.
    pub cancelled: bool,
    /// The block has ended and the things below are known.
    pub done: bool,
    pub warns: usize,
    pub sug: Option<String>,
}

/// A block the terminal wrote itself (`help`): its lines are kept here, not in the terminal (whose screen is the shell's). It stands
/// before the block of the prompt that was waiting when it was asked for (`anchor`).
#[derive(Clone, Debug)]
pub struct Local {
    pub anchor: u64,
    pub command: String,
    pub lines: Arc<Vec<Vec<Cell>>>,
    pub cwd: String,
    pub branch: Option<String>,
    pub at: String,
}

/// The keys of the blocks the terminal wrote itself have this bit, so that they never meet the line of a prompt.
pub const LOCAL: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Ok,
    Failed(i32),
    /// Ctrl+C (the design's status 130).
    Stopped,
}

/// A block as it is shown.
#[derive(Clone, Debug)]
pub struct Row {
    /// The line its prompt was on: what names it.
    pub key: u64,
    pub command: String,
    /// The folder (`~` for home) and branch, when they differ from the block above.
    pub header: Option<(String, Option<String>)>,
    pub state: State,
    /// The lines of the output (the end is exclusive), blank lines at its end left out.
    pub first: u64,
    pub end: u64,
    pub dur_ms: Option<u64>,
    pub at: String,
    pub warns: usize,
    pub open: bool,
    pub sug: Option<String>,
    /// The program's cursor (a line and a column) while the block runs and has the keys: it is drawn in the block, where the program
    /// is waiting for what is typed.
    pub cursor: Option<(u64, usize)>,
    /// The lines of a block the terminal wrote itself (`first .. end` count in them then, not in the terminal).
    pub own: Option<Arc<Vec<Vec<Cell>>>>,
}

impl Row {
    #[must_use]
    pub fn lines(&self) -> usize {
        (self.end - self.first) as usize
    }

    /// The text of the output, without the blanks at the ends of the lines.
    #[must_use]
    pub fn text(&self, term: &Term) -> String {
        match &self.own {
            Some(lines) => lines.iter().map(|l| l.iter().filter(|c| c.width > 0).map(|c| c.ch).collect::<String>().trim_end().to_owned()).collect::<Vec<_>>().join("\n"),
            None => text_of(term, self.first, self.end),
        }
    }

    /// Whether the output is long enough to be cut: a block that runs never is, so that what it writes now stays in view.
    #[must_use]
    pub fn collapsible(&self) -> bool {
        self.lines() > COLLAPSE_AT && self.state != State::Running
    }

    /// How many lines are drawn, and how many the button hides.
    #[must_use]
    pub fn shown(&self) -> (usize, usize) {
        let n = self.lines();
        if self.collapsible() && !self.open { (COLLAPSED, n - COLLAPSED) } else { (n, 0) }
    }

    /// `4.2 s · 17:22`: how long it took (when that was a second or more) and when it started.
    #[must_use]
    pub fn tail(&self) -> String {
        match self.dur_ms {
            Some(ms) if ms >= 1000 && self.state != State::Running => tf!("{:.1} с \u{b7} {}", "{:.1} s \u{b7} {}", ja: "{:.1} 秒 \u{b7} {}", pt: "{:.1} s \u{b7} {}", zh: "{:.1} 秒 \u{b7} {}", ms as f64 / 1000.0, self.at),
            _ => self.at.clone(),
        }
    }
}

/// What the pane asks of the machine while it takes blocks in.
pub struct Ctx<'a> {
    pub be: &'a dyn Backend,
    /// What was run before (for guessing what a mistyped command was).
    pub history: &'a [String],
}

/// What changed in the blocks since the last time.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Changes {
    pub started: bool,
    pub finished: bool,
}

pub struct Flow {
    pub meta: HashMap<u64, Meta>,
    /// The selected block (Ctrl+Up / Ctrl+Down, a click).
    pub sel: Option<u64>,
    pub scroll: Scroll,
    /// The view stays at the end as output arrives, until the user scrolls up.
    pub follow: bool,
    /// Blocks whose prompt was on an earlier line than this are cleared away (Ctrl+L, the menu's "Clear the screen").
    pub hidden_before: u64,
    /// A block to bring into view at the next frame (the selection moved to it).
    pub reveal: Option<u64>,
    /// A line of a block to bring to the middle of the view at the next frame (the find bar's current match): the block's key and
    /// the line (the terminal's, or the index in a block the terminal wrote itself).
    pub reveal_line: Option<(u64, u64)>,
    /// The blocks the terminal wrote itself, the oldest first.
    pub local: Vec<Local>,
    /// Commands sent from the composer whose output has not begun.
    pending: VecDeque<String>,
}

impl Default for Flow {
    fn default() -> Self {
        Self { meta: HashMap::new(), sel: None, scroll: Scroll::default(), follow: true, hidden_before: 0, reveal: None, reveal_line: None, local: Vec::new(), pending: VecDeque::new() }
    }
}

/// A path as the disk reads it: a distribution's `/mnt/c/..` is the `C:\..` of Windows.
#[must_use]
pub fn disk_path(p: &str) -> String {
    match p.strip_prefix("/mnt/") {
        Some(rest) if !rest.is_empty() && rest.as_bytes().get(1).is_none_or(|b| *b == b'/') => {
            let (d, tail) = rest.split_at(1);
            format!("{}:{}", d.to_uppercase(), if tail.is_empty() { "\\".to_owned() } else { tail.replace('/', "\\") })
        }
        _ => p.to_owned(),
    }
}

/// `C:\Users\me\src` as `~\src` for the home folder `C:\Users\me` (a path outside it stays as it is).
#[must_use]
pub fn short_path(path: &str, home: &str) -> String {
    let h = home.trim_end_matches(['\\', '/']);
    if !h.is_empty() && path.len() >= h.len() && path.is_char_boundary(h.len()) && path[..h.len()].eq_ignore_ascii_case(h) && matches!(path[h.len()..].chars().next(), None | Some('\\' | '/')) {
        format!("~{}", &path[h.len()..])
    } else {
        path.to_owned()
    }
}

/// Whether a line of the terminal has nothing on it.
fn blank(term: &Term, line: u64) -> bool {
    term.line(line).is_none_or(|l| l.iter().all(|c| (c.ch == ' ' || c.ch == '\0') && c.pen.bg == crate::vt::grid::Color::Default))
}

/// The end of the lines `start .. end` without the blank ones that close them.
fn trimmed(term: &Term, start: u64, mut end: u64) -> u64 {
    while end > start && blank(term, end - 1) {
        end -= 1;
    }
    end
}

/// The text of the lines `first .. end`, without the blanks at the ends of the lines.
#[must_use]
pub fn text_of(term: &Term, first: u64, end: u64) -> String {
    (first..end).map(|l| term.line_text(l).unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

impl Flow {
    /// A command was written to the shell from the composer.
    pub fn sent(&mut self, cmd: &str) {
        self.pending.push_back(cmd.to_owned());
        self.follow = true;
    }

    /// The line the output of a block starts at (after the last clear of the screen it made, or at the top of the screen a full-screen
    /// program drew on), clamped to what the terminal still keeps. A block that cleared its screen starts at the first line it wrote
    /// after that, not at the blank rows the clear left above the cursor (`upto`: no later than that line).
    fn start_of(term: &Term, b: &crate::vt::blocks::Block, upto: u64) -> u64 {
        let start = b.output_lines().map_or(0, |r| r.start).max(term.first_line());
        if b.wiped.is_some() && b.screen.is_none() {
            let mut at = start;
            while at < upto && blank(term, at) {
                at += 1;
            }
            return at;
        }
        start
    }

    /// The marks were read into `blocks`: blocks that began get their meta, blocks that ended get what is known at their end.
    pub fn take(&mut self, blocks: &Blocks, term: &Term, cx: &Ctx<'_>) -> Changes {
        let mut ch = Changes::default();
        for b in blocks.list() {
            if b.output.is_none() {
                continue;
            }
            if !self.meta.contains_key(&b.prompt) {
                // what was sent is what the block shows; a command nobody sent from here (a start-up script) shows what the screen had
                let command = self.pending.pop_front().unwrap_or_else(|| b.command.clone());
                let cwd = b.cwd.clone().unwrap_or_default();
                let branch = (!cwd.is_empty()).then(|| cx.be.branch(Path::new(&disk_path(&cwd)))).flatten();
                self.meta.insert(b.prompt, Meta { command, cwd, branch, at: cx.be.local_time(), ..Meta::default() });
                ch.started = true;
            }
            let Some(m) = self.meta.get_mut(&b.prompt) else { continue };
            if b.end.is_some() && !m.done {
                m.done = true;
                ch.finished = true;
                let (start, end) = (Self::start_of(term, b, b.end.unwrap_or(0)), b.end.unwrap_or(0));
                let end = trimmed(term, start, end.max(start));
                m.warns = (start..end).filter(|l| term.line_text(*l).is_some_and(|t| t.trim_start().starts_with("warning"))).count();
                let exit = if m.cancelled { None } else { b.exit };
                if exit.is_some_and(|c| c != 0) {
                    let head = text_of(term, start, end.min(start + 3));
                    m.sug = suggest::did_you_mean(&m.command, &head, exit, &cx.be.commands(), cx.history);
                }
            }
        }
        if self.meta.len() > blocks.list().len() {
            self.meta.retain(|k, _| blocks.list().iter().any(|b| b.prompt == *k));
        }
        ch
    }

    /// Ctrl+C was pressed: the running block, if there is one, is marked as stopped by the user.
    pub fn interrupted(&mut self, blocks: &Blocks) {
        if let Some(b) = blocks.last().filter(|b| b.running())
            && let Some(m) = self.meta.get_mut(&b.prompt)
        {
            m.cancelled = true;
        }
    }

    /// Everything above the prompt that waits (or the block that runs) is cleared away.
    pub fn clear(&mut self, blocks: &Blocks) {
        if let Some(b) = blocks.last() {
            self.hidden_before = b.prompt;
        }
        self.local.clear();
        self.sel = None;
    }

    /// The blocks as they are shown, the oldest first. `home` is the user's folder, written `~`. `takeover`: the running block has
    /// the keys (a program that is used by typing to it), so its output runs down to the cursor's line (where the program waits for
    /// what is typed) or to the last line it wrote, whichever is lower, and the cursor is shown in it. The screen's untouched rows
    /// under both are never part of it.
    #[must_use]
    pub fn rows(&self, blocks: &Blocks, term: &Term, home: &str, takeover: bool) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let (cr, cc) = term.grid().cursor();
        let cursor_line = term.end_line().saturating_sub(term.grid().rows() as u64) + cr as u64;
        let live_end = (cursor_line + 1).min(term.end_line());
        // a full-screen program drew over the rows of the screen it found: the blocks before it keep only the lines above that screen
        let mut cuts = vec![u64::MAX; blocks.list().len()];
        let mut cut = u64::MAX;
        for (i, b) in blocks.list().iter().enumerate().rev() {
            cuts[i] = cut;
            cut = cut.min(b.screen.unwrap_or(u64::MAX));
        }
        for (b, cut) in blocks.list().iter().zip(cuts) {
            let running = b.running();
            let live = running && takeover;
            let Some(start) = b.output.map(|_| Self::start_of(term, b, if live { cursor_line } else { b.end.unwrap_or(live_end) })) else { continue };
            if b.prompt < self.hidden_before {
                continue;
            }
            let Some(m) = self.meta.get(&b.prompt) else { continue };
            let end = if live { live_end.max(trimmed(term, start, term.end_line())).max(start) } else { trimmed(term, start, b.end.unwrap_or(live_end).max(start)) };
            let end = end.min(cut.max(start));
            let state = if running {
                State::Running
            } else {
                match (m.cancelled, b.exit) {
                    (true, e) if e != Some(0) => State::Stopped,
                    (_, Some(130)) => State::Stopped,
                    (_, Some(c)) if c != 0 => State::Failed(c),
                    _ => State::Ok,
                }
            };
            let cwd = short_path(&m.cwd, home);
            let here = (cwd.clone(), m.branch.clone());
            out.push(Row {
                key: b.prompt,
                command: m.command.clone(),
                header: None,
                state,
                first: start,
                end,
                dur_ms: if running { None } else { b.duration_ms() },
                at: m.at.clone(),
                warns: m.warns,
                open: m.open,
                sug: m.sug.clone(),
                cursor: (live && term.cursor_visible() && cursor_line >= start).then_some((cursor_line, cc)),
                own: None,
            });
            let last = out.len() - 1;
            out[last].header = Some(here);
        }
        // the terminal's own blocks go before the block that ran at the prompt they were asked for at
        for (i, l) in self.local.iter().enumerate() {
            let at = out.iter().position(|r| r.key & LOCAL == 0 && r.key >= l.anchor).unwrap_or(out.len());
            let row = Row {
                key: LOCAL | i as u64,
                command: l.command.clone(),
                header: Some((short_path(&l.cwd, home), l.branch.clone())),
                state: State::Ok,
                first: 0,
                end: l.lines.len() as u64,
                dur_ms: None,
                at: l.at.clone(),
                warns: 0,
                open: false,
                sug: None,
                cursor: None,
                own: Some(Arc::clone(&l.lines)),
            };
            out.insert(at, row);
        }
        // the folder and branch are written over a block only when they changed since the block above
        let mut prev: Option<(String, Option<String>)> = None;
        for r in &mut out {
            let here = r.header.take();
            if here != prev {
                r.header = here.clone();
            }
            prev = here;
        }
        out
    }

    pub fn row_meta_mut(&mut self, key: u64) -> Option<&mut Meta> {
        self.meta.get_mut(&key)
    }

    /// The block `d` places from the selected one (Ctrl+Up: -1); none selected starts from the end. Returns the key of the one now selected.
    pub fn select_step(&mut self, rows: &[Row], d: i8) -> Option<u64> {
        if rows.is_empty() {
            return None;
        }
        let cur = self.sel.and_then(|k| rows.iter().position(|r| r.key == k));
        let to = match cur {
            None => rows.len() - 1,
            Some(i) => (i as i64 + i64::from(d)).clamp(0, rows.len() as i64 - 1) as usize,
        };
        self.sel = Some(rows[to].key);
        self.sel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::backend::Backend;
    use crate::app::demo::Fake;

    const BEL: &str = "\x07";

    fn prompt(cwd: &str) -> String {
        format!("\x1b]9;9;\"{cwd}\"{BEL}\x1b]133;A{BEL}PS {cwd}> \x1b]133;B{BEL}")
    }

    /// A pane's worth of terminal: what the shell wrote goes in, the marks come out as blocks, the flow takes them.
    struct Rig {
        term: Term,
        blocks: Blocks,
        flow: Flow,
        be: std::sync::Arc<Fake>,
        hist: Vec<String>,
    }

    impl Rig {
        fn new() -> Self {
            Self { term: Term::new(60, 12), blocks: Blocks::default(), flow: Flow::default(), be: Fake::new(), hist: Vec::new() }
        }
        fn feed(&mut self, s: &str) -> Changes {
            self.term.feed(s.as_bytes());
            let marks = self.term.take_marks();
            self.blocks.ingest(marks, &self.term, Backend::now_ms(&*self.be));
            let be = self.be.clone();
            self.flow.take(&self.blocks, &self.term, &Ctx { be: &*be, history: &self.hist })
        }
        /// The command is sent from the composer and the shell echoes it, then runs it.
        fn run(&mut self, cwd: &str, cmd: &str, out: &str, code: i32) {
            self.flow.sent(cmd);
            self.feed(&format!("{}{cmd}\r\n\x1b]133;C{BEL}{out}", prompt(cwd)));
            self.feed(&format!("\x1b]133;D;{code}{BEL}"));
        }
        fn rows(&self) -> Vec<Row> {
            self.flow.rows(&self.blocks, &self.term, r"C:\Users\me", false)
        }
        fn text(&self, r: &Row) -> String {
            text_of(&self.term, r.first, r.end)
        }
    }

    #[test]
    fn a_command_comes_back_as_a_block_without_the_shells_prompt() {
        let mut g = Rig::new();
        g.run(r"C:\Users\me", "echo hi", "hi\r\n", 0);
        g.feed(&prompt(r"C:\Users\me"));
        let rows = g.rows();
        assert_eq!(rows.len(), 1, "the prompt that waits is not a block");
        assert_eq!(rows[0].command, "echo hi");
        assert_eq!(g.text(&rows[0]), "hi");
        assert_eq!(rows[0].state, State::Ok);
        assert!(!g.text(&rows[0]).contains("PS "), "what the shell printed between A and C is not shown");
    }

    #[test]
    fn the_command_shown_is_the_one_that_was_sent_even_when_the_screen_wrapped_it() {
        let mut g = Rig::new();
        let long = format!("echo {}", "x".repeat(100));
        g.run(r"C:\Users\me", &long, "ok\r\n", 0);
        assert_eq!(g.rows()[0].command, long);
    }

    #[test]
    fn a_command_nobody_sent_from_here_shows_what_the_screen_had() {
        let mut g = Rig::new();
        g.feed(&format!("{}whoami\r\n\x1b]133;C{BEL}me\r\n\x1b]133;D;0{BEL}", prompt(r"C:\Users\me")));
        assert_eq!(g.rows()[0].command, "whoami");
    }

    #[test]
    fn exit_codes_make_the_state() {
        let mut g = Rig::new();
        g.run(r"C:\a", "ok", "fine\r\n", 0);
        g.run(r"C:\a", "bad", "boom\r\n", 1);
        g.run(r"C:\a", "stopped", "", 130);
        g.run(r"C:\a", "git x", "no\r\n", 128);
        let s: Vec<State> = g.rows().iter().map(|r| r.state).collect();
        assert_eq!(s, [State::Ok, State::Failed(1), State::Stopped, State::Failed(128)]);
    }

    #[test]
    fn ctrl_c_makes_a_block_stopped_whatever_code_the_shell_gave() {
        let mut g = Rig::new();
        g.flow.sent("ping -t x");
        g.feed(&format!("{}ping -t x\r\n\x1b]133;C{BEL}Pinging\r\n", prompt(r"C:\a")));
        assert_eq!(g.rows()[0].state, State::Running);
        g.flow.interrupted(&g.blocks);
        g.feed(&format!("^C\r\n\x1b]133;D;1{BEL}"));
        assert_eq!(g.rows()[0].state, State::Stopped);
        assert_eq!(g.text(&g.rows()[0]), "Pinging\n^C");
        assert_eq!(g.rows()[0].sug, None);
    }

    #[test]
    fn a_running_block_ends_at_the_cursor_not_at_the_bottom_of_the_screen() {
        let mut g = Rig::new();
        g.flow.sent("build");
        g.feed(&format!("{}build\r\n\x1b]133;C{BEL}one\r\ntwo", prompt(r"C:\a")));
        let r = &g.rows()[0];
        assert_eq!(g.text(r), "one\ntwo");
        assert_eq!(r.tail(), "17:21");
    }

    #[test]
    fn the_folder_and_branch_are_written_only_when_they_changed() {
        let mut g = Rig::new();
        g.run(r"C:\Projects\WinRust", "a", "1\r\n", 0);
        g.run(r"C:\Projects\WinRust", "b", "2\r\n", 0);
        g.run(r"C:\Projects\atlas", "c", "3\r\n", 0);
        g.run(r"C:\Users\me\docs", "d", "4\r\n", 0);
        g.run(r"C:\Users\me\docs", "e", "5\r\n", 0);
        let h: Vec<Option<(String, Option<String>)>> = g.rows().iter().map(|r| r.header.clone()).collect();
        assert_eq!(h[0], Some((r"C:\Projects\WinRust".into(), Some("main".into()))));
        assert_eq!(h[1], None);
        assert_eq!(h[2], Some((r"C:\Projects\atlas".into(), Some("ui-v2".into()))));
        assert_eq!(h[3], Some((r"~\docs".into(), None)), "the home folder is ~");
        assert_eq!(h[4], None);
    }

    #[test]
    fn a_change_of_branch_alone_writes_the_header_again() {
        let mut g = Rig::new();
        g.run(r"C:\Projects\WinRust", "a", "1\r\n", 0);
        g.flow.meta.values_mut().for_each(|m| m.branch = Some("x".into()));
        g.run(r"C:\Projects\WinRust", "b", "2\r\n", 0);
        let rows = g.rows();
        assert!(rows[0].header.is_some() && rows[1].header.is_some());
    }

    #[test]
    fn long_output_is_cut_until_it_is_opened() {
        let mut g = Rig::new();
        let out: String = (0..40).map(|i| format!("l{i}\r\n")).collect();
        let mut t = Rig::new();
        t.term = Term::new(60, 50);
        t.run(r"C:\a", "long", &out, 0);
        let r = &t.rows()[0];
        assert_eq!((r.lines(), r.shown()), (40, (COLLAPSED, 26)));
        t.flow.meta.values_mut().for_each(|m| m.open = true);
        assert_eq!(t.rows()[0].shown(), (40, 0));
        g.run(r"C:\a", "short", "a\r\nb\r\n", 0);
        assert_eq!(g.rows()[0].shown(), (2, 0));
        let exact: String = (0..COLLAPSE_AT).map(|i| format!("{i}\r\n")).collect();
        t.run(r"C:\a", "edge", &exact, 0);
        assert_eq!(t.rows()[1].shown().1, 0, "eighteen lines are shown whole");
    }

    #[test]
    fn blank_lines_at_the_end_of_the_output_are_left_out() {
        let mut g = Rig::new();
        g.run(r"C:\a", "x", "a\r\n\r\n\r\n", 0);
        assert_eq!(g.rows()[0].lines(), 1);
        g.run(r"C:\a", "quiet", "", 0);
        assert_eq!(g.rows()[1].lines(), 0);
    }

    #[test]
    fn warnings_are_counted_in_a_block_that_worked() {
        let mut g = Rig::new();
        g.run(r"C:\a", "cargo build", "   Compiling x\r\nwarning: unused\r\nwarning: more\r\n    Finished\r\n", 0);
        assert_eq!(g.rows()[0].warns, 2);
        assert_eq!(g.rows()[0].state, State::Ok);
    }

    #[test]
    fn a_mistyped_command_is_offered_the_nearest_one() {
        let mut g = Rig::new();
        g.run(r"C:\a", "carg test", "carg: The term 'carg' is not recognized as a name of a cmdlet, function, script file, or executable program.\r\n", 1);
        assert_eq!(g.rows()[0].sug.as_deref(), Some("cargo test"));
        g.run(r"C:\a", "cargo nope", "error: no such command\r\n", 101);
        assert_eq!(g.rows()[1].sug, None);
    }

    #[test]
    fn the_time_and_the_duration_make_the_tail() {
        let mut g = Rig::new();
        g.flow.sent("slow");
        g.feed(&format!("{}slow\r\n\x1b]133;C{BEL}", prompt(r"C:\a")));
        g.be.tick(4_210);
        g.feed(&format!("x\r\n\x1b]133;D;0{BEL}"));
        assert_eq!(g.rows()[0].tail(), tf!("{:.1} с \u{b7} 17:21", "{:.1} s \u{b7} 17:21", ja: "{:.1} 秒 \u{b7} 17:21", pt: "{:.1} s \u{b7} 17:21", zh: "{:.1} 秒 \u{b7} 17:21", 4.2));
        g.run(r"C:\a", "fast", "", 0);
        assert_eq!(g.rows()[1].tail(), "17:21", "under a second the duration is not written");
    }

    #[test]
    fn clear_hides_what_is_above_the_prompt_that_waits() {
        let mut g = Rig::new();
        g.run(r"C:\a", "one", "1\r\n", 0);
        g.run(r"C:\a", "two", "2\r\n", 0);
        g.feed(&prompt(r"C:\a"));
        g.flow.clear(&g.blocks);
        assert!(g.rows().is_empty());
        g.run(r"C:\a", "three", "3\r\n", 0);
        assert_eq!(g.rows().iter().map(|r| r.command.as_str()).collect::<Vec<_>>(), ["three"]);
    }

    #[test]
    fn the_selection_steps_from_the_end() {
        let mut g = Rig::new();
        for c in ["a", "b", "c"] {
            g.run(r"C:\a", c, "x\r\n", 0);
        }
        let rows = g.rows();
        let key = |i: usize| Some(rows[i].key);
        assert_eq!(g.flow.select_step(&rows, -1), key(2), "none selected: the last one");
        assert_eq!(g.flow.select_step(&rows, -1), key(1));
        assert_eq!(g.flow.select_step(&rows, -1), key(0));
        assert_eq!(g.flow.select_step(&rows, -1), key(0), "it stops at the first");
        assert_eq!(g.flow.select_step(&rows, 1), key(1));
        assert_eq!(g.flow.select_step(&[], 1), None);
    }

    #[test]
    fn paths_are_written_short_and_read_from_the_disk() {
        assert_eq!(short_path(r"C:\Users\me", r"C:\Users\me"), "~");
        assert_eq!(short_path(r"c:\users\ME\x", r"C:\Users\me\"), r"~\x");
        assert_eq!(short_path(r"C:\Users\meek", r"C:\Users\me"), r"C:\Users\meek");
        assert_eq!(disk_path("/mnt/c/Projects/x"), r"C:\Projects\x");
        assert_eq!(disk_path("/mnt/d"), r"D:\");
        assert_eq!(disk_path("/home/me"), "/home/me");
        assert_eq!(disk_path("/mnt/cache"), "/mnt/cache");
    }

    #[test]
    fn what_scrolled_out_of_the_history_is_not_asked_for() {
        let mut g = Rig::new();
        let out: String = (0..30).map(|i| format!("{i}\r\n")).collect();
        g.run(r"C:\a", "many", &out, 0);
        let r = &g.rows()[0];
        assert!(r.first >= g.term.first_line());
    }
}
