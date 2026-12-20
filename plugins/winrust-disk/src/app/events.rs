//! The window's events as `winrust-ui` hands them over (the App impl): clicks, drags, keys, the wheel, messages, the timer, closing.
use super::*;
use winrust_common::t;

impl App for Disk {
    fn title(&self) -> String {
        t!("Диск WinRust", "WinRust Disk", ja: "WinRust ディスク", pt: "Disco WinRust", zh: "WinRust 磁盘").into()
    }

    fn min_size(&self) -> (f32, f32) {
        (760.0, 520.0)
    }

    fn caption_height(&self) -> f32 {
        56.0
    }

    fn start(&mut self, hwnd: isize) {
        self.hwnd = hwnd;
        if self.block().is_none() && matches!(self.phase, Phase::Idle) && self.data.is_none() && self.cur().is_some_and(|d| d.ntfs() || self.slow_ok.contains(&d.letter)) {
            self.start_scan();
        }
    }

    fn demo_clicks(&self) -> Vec<Id> {
        match self.demo {
            DemoHook::None => Vec::new(),
            DemoHook::Menu(_) => vec![ID_DEMO],
            DemoHook::Confirm => vec![ID_DLG_OK],
        }
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.paint(c, f);
    }

    fn click(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        let hovered = self.record_of(id);
        match id {
            ID_DEMO => {
                // the context menu of the design, at (380, 300) of the window
                if let DemoHook::Menu(item) = self.demo {
                    self.open_menu(Some(item), 380.0, 300.0, cx);
                }
            }
            ID_UP => self.up(),
            ID_RESCAN => self.rescan(cx),
            ID_VIEW => self.view = ViewMode::Map,
            i if i == ID_VIEW + 1 => self.view = ViewMode::List,
            ID_MAP if b == Button::Right => self.open_menu(None, x, y, cx),
            ID_BLOCK_RUN => match self.block() {
                Some(Block::Admin) => self.elevate(cx),
                Some(Block::Fs) => self.go_slow(cx),
                _ => self.rescan(cx),
            },
            ID_BLOCK_ALT => self.go_slow(cx),
            ID_EMPTY_UP => self.up(),
            ID_DLG_CANCEL | ID_DLG_SCRIM => self.dlg = None,
            ID_DLG_OK => self.confirm_delete(cx),
            ID_TOAST_UNDO => self.undo(),
            i if (ID_DLG_OPT..ID_DLG_OPT + 2).contains(&i) => {
                if let Some(d) = self.dlg.as_mut() {
                    d.how = if i == ID_DLG_OPT { How::Permanently } else { How::RecycleBin };
                }
            }
            i if (ID_DRIVE..ID_DRIVE + 10).contains(&i) => self.pick_drive((i - ID_DRIVE) as usize, cx),
            i if (ID_CRUMB..ID_CRUMB + 20).contains(&i) => self.zoom_to((i - ID_CRUMB) as usize),
            i if (ID_ACT..ID_ACT + 4).contains(&i) => self.detail_action((i - ID_ACT) as usize, cx),
            i if (ID_TOP..ID_TOP + 5).contains(&i) => self.top_click((i - ID_TOP) as usize),
            i if (ID_LEGEND..ID_LEGEND + 20).contains(&i) => self.legend_click((i - ID_LEGEND) as usize),
            i if (ID_TILE..ID_TILE + 400).contains(&i) => {
                if let Some(t) = hovered {
                    if b == Button::Right {
                        self.open_menu(Some(t), x, y, cx);
                    } else if cx.mods.ctrl {
                        // Ctrl+click shows a folder (or a file) in the file manager instead of going into it (#369)
                        self.reveal(Some(t));
                    } else if self.data.as_ref().is_some_and(|d| d.is_dir(t)) {
                        self.open(t);
                    } else {
                        self.sel = if self.sel == Some(t) { None } else { Some(t) };
                    }
                }
            }
            i if i >= ID_LIST + 2 => {
                if let Some(r) = hovered {
                    if b == Button::Right {
                        self.open_menu(Some(r), x, y, cx);
                    } else if cx.mods.ctrl {
                        self.reveal(Some(r)); // the same in the list (#369)
                    } else if self.data.as_ref().is_some_and(|d| d.is_dir(r)) {
                        self.open(r);
                    } else {
                        self.sel = if self.sel == Some(r) { None } else { Some(r) };
                    }
                }
            }
            i => {
                if let (Some(ColItem::Title(k)), Button::Left) = (col_of(ID_COLS, i), b) {
                    self.cols.sort_by(k);
                    self.resort();
                }
            }
        }
        cx.invalidate();
    }

    fn down(&mut self, id: Id, _b: Button, x: f32, y: f32, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_down(&mut self.list.scroll, y, now);
        } else if id == scroll::bar_id(ID_SIDE) {
            scroll::bar_down(&mut self.side, y, now);
        } else if let Some(ColItem::Grip(k)) = col_of(ID_COLS, id) {
            self.cols.grip_down(k, x);
        }
        cx.invalidate();
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_drag(&mut self.list.scroll, y, now);
        } else if id == scroll::bar_id(ID_SIDE) {
            scroll::bar_drag(&mut self.side, y, now);
        } else if matches!(col_of(ID_COLS, id), Some(ColItem::Grip(_))) {
            self.cols.grip_drag(x);
        }
        cx.invalidate();
    }

    fn release(&mut self, id: Id, cx: &mut Cx) {
        if id == scroll::bar_id(ID_LIST) {
            scroll::bar_up(&mut self.list.scroll);
        } else if id == scroll::bar_id(ID_SIDE) {
            scroll::bar_up(&mut self.side);
        } else if matches!(col_of(ID_COLS, id), Some(ColItem::Grip(_))) {
            self.cols.grip_up();
        }
        cx.invalidate();
    }

    fn wheel(&mut self, _id: Option<Id>, _dx: f32, dy: f32, _m: Mods, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if self.view == ViewMode::List {
            scroll::wheel(&mut self.list.scroll, cx.pointer, dy, ROW_H, now);
        }
        scroll::wheel(&mut self.side, cx.pointer, dy, 32.0, now);
        cx.invalidate();
    }

    fn key(&mut self, vk: u32, m: Mods, cx: &mut Cx) -> bool {
        const ESC: u32 = 0x1B;
        const ENTER: u32 = 0x0D;
        const BACK: u32 = 0x08;
        const TAB: u32 = 0x09;
        const DEL: u32 = 0x2E;
        const F5: u32 = 0x74;
        // the dialog has the keyboard: Enter is its button, Esc its Cancel, the arrows choose
        if self.dlg.is_some() {
            match vk {
                ENTER => self.confirm_delete(cx),
                ESC => self.dlg = None,
                0x26 | 0x28 => {
                    if let Some(d) = self.dlg.as_mut() {
                        d.how = if d.how == How::Permanently { How::RecycleBin } else { How::Permanently };
                    }
                }
                _ => return true,
            }
            cx.invalidate();
            return true;
        }
        let target = self.target();
        // Tab has put the keyboard on a button of the details column (a row of "Biggest here", a category of the legend, an action):
        // Enter is that button's click, and not "open the selected folder".
        let on_button = cx.focus.is_some_and(|f| (ID_LEGEND..ID_LEGEND + 20).contains(&f) || (ID_ACT..ID_ACT + 4).contains(&f) || (ID_TOP..ID_TOP + 5).contains(&f));
        let used = match vk {
            ENTER if on_button => false,
            ESC => {
                if self.sel.is_some() {
                    self.sel = None;
                } else if self.pin_hl.is_some() {
                    self.pin_hl = None;
                } else {
                    cx.close_window();
                }
                true
            }
            BACK => {
                self.up();
                true
            }
            F5 => {
                self.rescan(cx);
                true
            }
            TAB => {
                self.next_drive(cx);
                true
            }
            DEL => match target {
                Some(t) => {
                    self.ask_delete(t);
                    true
                }
                None => false,
            },
            ENTER => match target.filter(|&t| self.data.as_ref().is_some_and(|d| d.is_dir(t))) {
                Some(t) => {
                    self.open(t);
                    true
                }
                None => false,
            },
            _ if self.view == ViewMode::List && self.ready() => self.list_key(vk, m),
            _ => false,
        };
        if used {
            cx.invalidate();
        }
        used
    }

    fn command(&mut self, tag: u32, choice: usize, cx: &mut Cx) {
        if tag == TAG_MENU {
            let id = self.menu_on.take();
            self.act(choice, id, cx);
        }
        cx.invalidate();
    }

    fn message(&mut self, msg: u32, _wp: usize, _lp: isize, cx: &mut Cx) {
        if msg == MSG_WAKE {
            self.drain(cx);
        }
    }

    fn wake(&mut self, cx: &mut Cx) {
        if let Some(p) = &self.pending {
            let left = p.due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.flush_pending();
            } else {
                cx.wake_in(left.as_millis() as u32 + 20);
            }
        }
        cx.invalidate();
    }

    fn close(&mut self, _cx: &mut Cx) -> bool {
        // what is waiting for its toast to end goes to the bin now: the process ends with the window, and nothing may be left half done
        if let Some(p) = self.pending.take() {
            let _ = self.be.delete(&[p.path], How::RecycleBin, true, self.hwnd);
        }
        true
    }
}
