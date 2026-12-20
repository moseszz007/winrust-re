//! The window's side of the terminal: the events of `winrust-ui` (pointer, wheel, keys, text, messages of the session threads) become what
//! the model does. Nothing here knows of an `HWND`.
use winrust_common::t;
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Frame, Id, Mods};
use winrust_ui::gfx::{Canvas, Rect};
use winrust_ui::widgets::scroll::{self, bar_id};

use super::actions::Action;
use super::draw::{CAPTION_H, ID_BAR, ID_BLOCK, ID_COMMANDS, ID_DEMO, ID_FLOW, ID_INPUT, ID_NEWTAB, ID_PANE, ID_PICKER, ID_POP, ID_START, ID_TAB, ID_TAB_X, ID_VIEW, MAX_TABS, OTHER};
use super::model::{MSG_OUTPUT, MSG_PROFILES, TAG_BLOCK, TAG_CLOSE, Terminal};
use super::paint_settings::ID_SET_BODY;
use super::over::Over;
use super::paint_find::{ID_FIND_BAR, ID_FIND_CLOSE, ID_FIND_FIELD, ID_FIND_NEXT, ID_FIND_PREV};
use super::paint_palette::ID_PAL_FIELD;

/// What a render opens before it takes the picture (the shell picker of the design).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hook {
    None,
    Picker,
    /// The menu of the second block.
    BlockMenu,
}



impl App for Terminal {
    fn title(&self) -> String {
        t!("Терминал", "Terminal", ja: "ターミナル", pt: "Terminal", zh: "终端").to_owned()
    }

    fn caption_height(&self) -> f32 {
        CAPTION_H
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.paint(c, f);
    }

    fn demo_clicks(&self) -> Vec<Id> {
        match self.hook {
            Hook::None => Vec::new(),
            Hook::Picker => vec![ID_PICKER],
            Hook::BlockMenu => vec![ID_DEMO],
        }
    }

    fn down(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if id >= OTHER {
            // the items of a pane without the keys lie under its own item: they are never what the pointer is on
            return;
        }
        if self.over_down(id, b, x, y, cx) {
            return;
        }
        if (ID_FIND_BAR..=ID_FIND_CLOSE).contains(&id) {
            // the find bar takes the keys; in its field the caret goes where the pointer is
            let now = winrust_ui::anim::now_ms();
            if let Some(fd) = self.find.as_mut() {
                fd.typing = true;
                if id == ID_FIND_FIELD && b == Button::Left {
                    fd.tf.mouse_down(x, cx.mods.shift, now);
                }
            }
            cx.invalidate();
            return;
        }
        if let Some(fd) = self.find.as_mut() {
            // a click anywhere else gives the keys back to the pane; the bar stays, with its marks
            fd.typing = false;
        }
        if (ID_PANE..ID_PANE + super::tab::MAX_PANES as Id).contains(&id) {
            // a pane that does not have the keys takes them, as the design's `onMouseDown` does
            self.focus_pane((id - ID_PANE) as usize, cx);
        } else if id == bar_id(ID_FLOW) && b == Button::Left {
            let now = winrust_ui::anim::now_ms();
            if let Some(t) = self.tab_mut() {
                scroll::bar_down(&mut t.flow.scroll, y, now);
            }
        } else if id == ID_INPUT && b == Button::Left {
            self.input_down(x, cx.mods.shift);
        } else if id == ID_VIEW {
            self.view_down(b, x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id >= ID_BLOCK && b == Button::Left && (id - ID_BLOCK) % 8 == 0 {
            self.pick_down(((id - ID_BLOCK) / 8) as usize, x, y, cx.mods.shift);
        } else if id == ID_BAR && b == Button::Left {
            let top = self.geo.bar.y + self.geo.thumb.0;
            let on_thumb = y >= top && y <= top + self.geo.thumb.1;
            self.bar_grab = if on_thumb { y - top } else { self.geo.thumb.1 / 2.0 };
            if let Some(t) = self.tab_mut() {
                t.bar_held = true;
            }
            self.bar_to(y, self.bar_grab);
        }
        cx.invalidate();
    }

    fn double(&mut self, id: Id, cx: &mut Cx) {
        if id == ID_FIND_FIELD
            && let Some(fd) = self.find.as_mut()
        {
            fd.tf.select_word();
            cx.invalidate();
        } else if id == ID_INPUT
            && let Some(t) = self.tab_mut()
        {
            t.composer.tf.select_word();
        } else if id >= ID_BLOCK && (id - ID_BLOCK) % 8 == 0 {
            let (x, y) = cx.pointer.unwrap_or_default();
            self.pick_word(((id - ID_BLOCK) / 8) as usize, x, y);
            cx.invalidate();
        }
    }

    fn drag(&mut self, id: Id, x: f32, y: f32, cx: &mut Cx) {
        if id == bar_id(ID_SET_BODY) {
            let now = winrust_ui::anim::now_ms();
            if let Some(Over::Settings(p)) = self.over.as_mut() {
                scroll::bar_drag(&mut p.scroll, y, now);
            }
            cx.invalidate();
        } else if id == ID_PAL_FIELD {
            let now = winrust_ui::anim::now_ms();
            if let Some(p) = self.palette_mut() {
                p.tf.mouse_drag(x, now);
            }
            cx.invalidate();
        } else if id == ID_FIND_FIELD {
            let now = winrust_ui::anim::now_ms();
            if let Some(fd) = self.find.as_mut() {
                fd.tf.mouse_drag(x, now);
            }
            cx.invalidate();
        } else if id == bar_id(ID_FLOW) {
            let now = winrust_ui::anim::now_ms();
            if let Some(t) = self.tab_mut() {
                scroll::bar_drag(&mut t.flow.scroll, y, now);
            }
        } else if id == ID_INPUT {
            self.input_drag(x);
        } else if id == ID_VIEW {
            self.view_drag(x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id >= ID_BLOCK {
            self.pick_drag(x, y, cx);
        } else if id == ID_BAR {
            self.bar_to(y, self.bar_grab);
            cx.invalidate();
        }
    }

    fn release(&mut self, id: Id, cx: &mut Cx) {
        if id == bar_id(ID_SET_BODY) {
            if let Some(Over::Settings(p)) = self.over.as_mut() {
                scroll::bar_up(&mut p.scroll);
            }
        } else if id == ID_PAL_FIELD {
            if let Some(p) = self.palette_mut() {
                p.tf.mouse_up();
            }
        } else if id == ID_FIND_FIELD {
            if let Some(fd) = self.find.as_mut() {
                fd.tf.mouse_up();
            }
        } else if id == bar_id(ID_FLOW) {
            if let Some(t) = self.tab_mut() {
                scroll::bar_up(&mut t.flow.scroll);
                t.flow.follow = Terminal::at_end(&t.flow.scroll);
            }
        } else if id == ID_VIEW {
            let (x, y) = cx.pointer.unwrap_or_default();
            self.view_up(x, y, cx.mods.ctrl, cx.mods.shift, cx);
        } else if id >= ID_BLOCK {
            self.pick_up();
            cx.invalidate();
        } else if id == ID_BAR
            && let Some(t) = self.tab_mut()
        {
            t.bar_held = false;
            cx.invalidate();
        }
    }

    fn click(&mut self, id: Id, b: Button, x: f32, y: f32, cx: &mut Cx) {
        if id >= OTHER || self.over.is_some() {
            return;
        }
        if b == Button::Left && id == ID_COMMANDS {
            self.toggle_palette(cx);
            return;
        }
        if b == Button::Left && matches!(id, ID_FIND_PREV | ID_FIND_NEXT | ID_FIND_CLOSE) {
            match id {
                ID_FIND_PREV => self.find_step(-1, cx),
                ID_FIND_NEXT => self.find_step(1, cx),
                _ => self.close_find(cx),
            }
            return;
        }
        if id >= ID_BLOCK {
            let (i, part) = (((id - ID_BLOCK) / 8) as usize, ((id - ID_BLOCK) % 8) as usize);
            let Some(&key) = self.geo.keys.get(i) else { return };
            match (b, part) {
                (Button::Right, _) => self.block_menu(key, Rect::new(x, y, 1.0, 1.0), cx),
                // a drag that selected text is not a click on the block
                (Button::Left, 0) if !self.picked() => self.click_block(key, cx),
                (Button::Left, 1..=3) => self.block_command(key, part - 1, cx),
                (Button::Left, 4) => self.toggle_block(key, cx),
                (Button::Left, 5) => {
                    let sug = self.tab().and_then(|t| t.flow.meta.get(&key)).and_then(|m| m.sug.clone());
                    if let (Some(s), Some(t)) = (sug, self.tab_mut()) {
                        t.composer.set(&s);
                        cx.invalidate();
                    }
                }
                _ => {}
            }
        } else if (ID_POP..ID_POP + 8).contains(&id) && b == Button::Left {
            self.pick_row((id - ID_POP) as usize, cx);
        } else if (ID_START..ID_START + 4).contains(&id) && b == Button::Left {
            if let Some(cmd) = self.tab().and_then(|t| t.starters.get((id - ID_START) as usize).cloned()) {
                self.starter(&cmd, cx);
            }
        } else if (ID_TAB..ID_TAB + MAX_TABS as Id).contains(&id) {
            let i = (id - ID_TAB) as usize;
            match b {
                Button::Left => self.go_tab(i, cx),
                Button::Middle => self.close_tab(i, cx),
                Button::Right => {}
            }
        } else if (ID_TAB_X..ID_TAB_X + MAX_TABS as Id).contains(&id) && b == Button::Left {
            self.close_tab((id - ID_TAB_X) as usize, cx);
        } else if id == ID_NEWTAB && b == Button::Left {
            self.run(Action::NewTab(None), cx);
        } else if id == ID_PICKER && b == Button::Left {
            self.open_picker(cx);
        } else if id == ID_DEMO && self.hook == Hook::BlockMenu {
            // where a right click on the second block's command row would be
            if let Some(key) = self.rows_now().get(1).map(|r| r.key) {
                self.block_menu(key, Rect::new(760.0, 372.0, 1.0, 1.0), cx);
            }
        }
    }

    fn wheel_at(&mut self, _id: Option<Id>, x: f32, y: f32, _dx: f32, dy: f32, mods: Mods, cx: &mut Cx) {
        if let Some(Over::Palette(_)) = self.over {
            // the palette's list moves a row a notch
            let n = self.palette_rows().1.len();
            if let Some(p) = self.palette_mut() {
                let rows = super::palette::ROWS;
                p.top = (p.top as i64 - dy.round() as i64).clamp(0, n.saturating_sub(rows) as i64) as usize;
                p.sel = p.sel.clamp(p.top, (p.top + rows).min(n).saturating_sub(1).max(p.top));
            }
            cx.invalidate();
            return;
        }
        if let Some(Over::Settings(p)) = self.over.as_mut() {
            let now = winrust_ui::anim::now_ms();
            scroll::wheel(&mut p.scroll, Some((x, y)), dy, 20.0, now);
            cx.invalidate();
            return;
        }
        if self.over.is_some() {
            return;
        }
        if y >= CAPTION_H {
            // the wheel scrolls the pane under the pointer, whether it has the keys or not
            let p = self.bar.panes.iter().position(|r| r.contains(x, y)).unwrap_or_else(|| self.tabs.get(self.active).map_or(0, |t| t.focus));
            self.with_pane(p, |t| t.wheel(x, y, dy, mods.ctrl, mods.shift, cx));
        }
    }

    fn key(&mut self, vk: u32, mods: Mods, cx: &mut Cx) -> bool {
        let alt = cx.alt;
        self.press(vk, mods.ctrl, mods.shift, alt, cx)
    }

    fn text(&mut self, s: &str, cx: &mut Cx) {
        self.type_text(s, cx);
    }

    fn command(&mut self, tag: u32, choice: usize, cx: &mut Cx) {
        if tag == TAG_BLOCK {
            self.block_menu_choice(choice, cx);
        } else if tag == TAG_CLOSE && choice == 1 {
            self.closing = true;
            cx.close_window();
        }
    }

    fn close(&mut self, cx: &mut Cx) -> bool {
        self.may_close(cx)
    }

    fn message(&mut self, msg: u32, wp: usize, _lp: isize, cx: &mut Cx) {
        match msg {
            MSG_OUTPUT => self.output(wp as u32, cx),
            MSG_PROFILES => self.refresh_profiles(),
            _ => {}
        }
    }

    fn start(&mut self, hwnd: isize) {
        self.hwnd.store(hwnd, std::sync::atomic::Ordering::SeqCst);
        self.be.set_window(hwnd);
        // output that came before the window could be told is taken in now
        let mut cx = Cx::default();
        self.output_all(&mut cx);
    }
}
