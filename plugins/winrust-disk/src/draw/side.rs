//! The details panel at the right: the drive, the item in focus, the biggest of the level.
use super::*;
use winrust_common::{t, tf};

impl Disk {
    // -----------------------------------------------------------------------------------------------------------------
    // the details panel

    pub(super) fn draw_side(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, cats: &[Category], hl: Option<Category>) {
        c.fill(r, 14.0, look::SIDE);
        c.ring(r, 14.0, 1.0, Rgba::white(0.05));
        let content_h = self.side_h.max(r.h);
        let mut used_h = 0.0;
        // the scroll state is out of `self` while the content is drawn, which needs the rest of it
        let mut sc = std::mem::take(&mut self.side);
        self.side_reveal = None;
        scroll(c, f, ID_SIDE, r, &mut sc, content_h, |c, f, v| used_h = self.side_content(c, f, v, cats, hl));
        // What was just drawn is what the next wheel notch and the bar's thumb must be measured against, not the frame before it.
        sc.set_extent(used_h.max(r.h), r.h);
        // A row that Tab has just reached is brought into view once; a column that kept pulling it back would fight the wheel.
        match self.side_reveal.take() {
            Some((id, top, h)) if self.side_focus != Some(id) => {
                sc.ensure_visible(top - 4.0, h + 8.0, f.now);
                self.side_focus = Some(id);
            }
            Some(_) => {}
            None => self.side_focus = None,
        }
        self.side = sc;
        // the height is known only once drawn: a frame more when it changed
        if (used_h - self.side_h).abs() > 0.5 {
            self.side_h = used_h;
            f.due(f.now);
        }
    }

    /// The panel's content from its top (16 in): the drive, the item in focus, the biggest of the level. Returns its height.
    fn side_content(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, v: &View, cats: &[Category], hl: Option<Category>) -> f32 {
        let (x, w) = (v.r.x + 16.0, v.r.w - 32.0);
        let mut y = 16.0;
        let ready = self.ready();
        let d = self.cur().cloned();
        let total = d.as_ref().map_or(0, |d| d.total);
        let used = self.data.as_ref().map_or(0, |d| d.used());
        // What Windows says the drive holds (capacity less free), and how much of it the files read cannot account for: the file table
        // itself and the folders' indexes, the space of the volume's own metadata and shadow copies. It is shown as what it is, and is
        // never added to the files' sizes (the total of the files is allocated space, and each file record counts once).
        let drive_used = d.as_ref().map_or(used, |d| d.total.saturating_sub(d.free));
        let unattributed = if ready { drive_used.saturating_sub(used) } else { 0 };
        let label = d.as_ref().map_or(String::new(), |d| format!("{} ({}:)", d.label, d.letter));

        // the drive: its name and how full it is, a bar split by category, the legend
        c.text(&label, Rect::new(x, v.at(y), w, 16.0), font(13.0, 600), ui::T1, Align::Start);
        let ut = tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", human(drive_used), human(total));
        c.text(&ut, Rect::new(x, v.at(y), w, 16.0), font(12.0, 400).tabular(), ui::T3, Align::End);
        y += 16.0 + 10.0;
        let bar = Rect::new(x, v.at(y), w, 10.0);
        c.fill(bar, 5.0, Rgba::white(0.08));
        let data_totals = self.data.as_ref().map(|d| d.totals);
        c.masked(bar, 5.0, Xf::NONE, |c| {
            let mut sx = bar.x;
            match (ready, data_totals) {
                (true, Some(t)) => {
                    for cat in cats {
                        let sw = t[*cat as usize] as f32 / total.max(1) as f32 * w;
                        let dimmed = hl.is_some_and(|h| h != *cat);
                        let a = f.tween(ID_LEGEND + 50 + *cat as Id, 13, if dimmed { 0.25 } else { 1.0 }, 200, EASE);
                        c.fill(Rect::new(sx, bar.y, sw, 10.0), 0.0, look::rgb(look::cat_color(*cat)).fade(a));
                        sx += sw + 2.0;
                    }
                    if unattributed > 0 {
                        c.fill(Rect::new(sx, bar.y, unattributed as f32 / total.max(1) as f32 * w, 10.0), 0.0, Rgba::white(0.28).fade(if hl.is_some() { 0.25 } else { 1.0 }));
                    }
                }
                _ => {
                    let sw = if total == 0 { 0.0 } else { (used.max(d.as_ref().map_or(0, |d| total.saturating_sub(d.free))) as f32 / total as f32 * w).min(w) };
                    c.fill(Rect::new(bar.x, bar.y, sw, 10.0), 0.0, Rgba::white(0.28));
                }
            }
        });
        y += 10.0 + 10.0;
        if ready {
            let free = d.as_ref().map_or(0, |d| d.free);
            let lf = font(12.0, 400);
            let sf = font(12.0, 500).tabular();
            let mut entries: Vec<(String, Rgba, String, bool)> = cats.iter().map(|c0| (c0.label().to_string(), look::rgb(look::cat_color(*c0)), human(self.data.as_ref().map_or(0, |d| d.totals[*c0 as usize])), true)).collect();
            // (a remainder under half a percent of the drive is too thin to show on the bar and is left out of the legend)
            if unattributed.saturating_mul(200) >= total && unattributed > 0 {
                entries.push((t!("Неучтено", "Unaccounted", ja: "未計上", pt: "Não contabilizado", zh: "未计入").into(), Rgba::white(0.28), human(unattributed), false));
            }
            entries.push((t!("Свободно", "Free", ja: "空き", pt: "Livre", zh: "可用").into(), Rgba::white(0.14), human(free), false));
            // wrapped, 24 high, 2 apart, 6 in from the edges of the 280 they stand in
            let (mut lx, mut ly) = (x - 6.0, y);
            for (k, (name, tone, size, is_cat)) in entries.iter().enumerate() {
                let lw = c.measure(name, lf).ceil();
                let iw = 6.0 + 8.0 + 6.0 + lw + 6.0 + c.measure(size, sf).ceil() + 6.0;
                if lx + iw > x - 6.0 + w + 12.0 + 0.5 && lx > x - 6.0 {
                    lx = x - 6.0;
                    ly += 24.0 + 2.0;
                }
                let b = Rect::new(lx, v.at(ly), iw, 24.0);
                // a category is a button (it pins the highlight of the map: a click or Enter); Free is only a label
                let hot = if *is_cat { f.focusable(ID_LEGEND + k as Id, b) } else { f.item(ID_LEGEND + k as Id, b) };
                if *is_cat {
                    f.hand();
                    if hot.focus {
                        self.side_reveal = Some((ID_LEGEND + k as Id, ly, 24.0));
                    }
                }
                let dim = if *is_cat { hl.is_some_and(|h| Some(h) != cats.get(k).copied()) } else { hl.is_some() };
                let op = f.tween(ID_LEGEND + k as Id, 13, if dim { 0.5 } else { 1.0 }, 200, EASE);
                c.fill(b, 7.0, Rgba::white(0.07 * hot.hover));
                ring_focus(c, b, 7.0, hot.focus);
                c.fill(Rect::new(b.x + 6.0, b.cy() - 4.0, 8.0, 8.0), 2.5, tone.fade(op));
                c.text(name, Rect::new(b.x + 6.0 + 8.0 + 6.0, b.y, iw, b.h), lf, ui::T1.fade(op), Align::Start);
                c.text(size, Rect::new(b.x + 6.0 + 8.0 + 6.0 + lw + 6.0, b.y, iw, b.h), sf, ui::T3.fade(op), Align::Start);
                lx += iw + 2.0;
            }
            y = ly + 24.0;
        } else {
            let note = if self.scanning() {
                t!("Сортировка по типу по мере сканирования…", "Sorting by type as the scan goes…", ja: "スキャン中に種類で並べ替えています…", pt: "Classificando por tipo conforme a verificação avança…", zh: "扫描过程中按类型排序…")
            } else {
                t!("Просканируйте диск, чтобы увидеть, что занимает место.", "Scan the drive to see what takes the space.", ja: "ドライブをスキャンして、何が容量を使っているか確認します。", pt: "Verifique a unidade para ver o que ocupa o espaço.", zh: "扫描驱动器以查看空间被什么占用。")
            };
            let nf = font(12.5, 400);
            let lines = c.lines(note, nf, w).max(1);
            for (i, l) in wrap(c, note, nf, w).iter().enumerate() {
                c.text(l, Rect::new(x, v.at(y + i as f32 * 18.75), w, 18.75), nf, ui::T3, Align::Start);
            }
            y += lines as f32 * 18.75;
        }
        if !ready {
            return y + 16.0;
        }

        // the item in focus (the pointer's, else the selected one, else the folder)
        let focus = self.focus(self.hot);
        y += 18.0;
        c.fill(Rect::new(x, v.at(y), w, 1.0), 0.0, Rgba::white(0.07));
        y += 1.0 + 16.0;
        let Some(data) = self.data.as_ref() else { return y };
        let cur = self.nav.current();
        let id = focus.unwrap_or(cur);
        let (is_file, size, name, path) = {
            let at_root = focus.is_none() && cur == ROOT;
            (
                focus.is_some() && !data.is_dir(id),
                if id == ROOT { drive_used.max(data.used()) } else { data.size(id) },
                if at_root { label.clone() } else { data.name(id).to_string() },
                if id == ROOT { format!("{}:\\", self.letter()) } else { data.path(id) },
            )
        };
        let cat = data.category(id);
        let at_root = focus.is_none() && cur == ROOT;
        let tile_bg = if focus.is_some() { look::dark_of(look::rgb(look::cat_color(cat)), 0.8) } else { look::dark_of(accent(), 0.7) };
        let nf = font(13.0, 600);
        let name_lines = c.lines(&name, nf, w - 36.0 - 10.0).max(1) as f32;
        let hdr = (name_lines * 16.9 + 2.0 + 14.5).max(36.0);
        let ic = Rect::new(x, v.at(y), 36.0, 36.0);
        c.fill(ic, 10.0, tile_bg);
        let icon = if is_file { look::ICON_FILE } else if at_root { if d.as_ref().is_some_and(|d| d.removable) { look::ICON_USB } else { look::ICON_DRIVE } } else { look::ICON_FOLDER };
        c.icon(icon, (ic.cx(), ic.cy()), 18.0, 1.9, Rgba::pure_white(1.0), 0.0);
        let tx = x + 36.0 + 10.0;
        for (n, l) in wrap(c, &name, nf, w - 46.0).iter().enumerate() {
            c.text(l, Rect::new(tx, v.at(y + n as f32 * 16.9), w - 46.0, 16.9), nf, ui::T1, Align::Start);
        }
        c.text_fit(&path, Rect::new(tx, v.at(y + name_lines * 16.9 + 2.0), w - 46.0, 14.5), font(12.0, 400), ui::T3, Align::Start);
        y += hdr + 12.0;
        // the size, big, and what share it is
        let share = if at_root {
            tf!("заполнено на {}% · {}", "{}% full · {}", ja: "{}% 使用 · {}", pt: "{}% cheio · {}", zh: "已用 {}% · {}", (drive_used as f64 / total.max(1) as f64 * 100.0).round(), human(total))
        } else {
            tf!("{} от {}:", "{} of {}:", ja: "{} / {}:", pt: "{} de {}:", zh: "{} / {}：", pct(size, used), self.letter())
        };
        let bigf = font(26.0, 600).tracking(-0.02).tabular();
        let bw = c.measure(&human(size), bigf).ceil();
        c.text(&human(size), Rect::new(x, v.at(y), bw + 2.0, 31.5), bigf, ui::T1, Align::Start);
        c.text(&share, Rect::new(x + bw + 8.0, v.at(y + 4.0), w - bw - 8.0, 31.5), font(12.5, 400), ui::T3, Align::Start);
        y += 31.5 + 12.0;
        // three facts
        let parent_path = if id == ROOT { String::new() } else { data.path(data.tree.recs.get(&id).map_or(ROOT, |r| r.parent)) };
        let (fc, dc) = data.counts(id);
        let facts: [(&str, String); 3] = if is_file {
            let ext = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_uppercase());
            [
                (t!("Тип", "Type", ja: "種類", pt: "Tipo", zh: "类型"), tf!("файл {}", "{} file", ja: "{} ファイル", pt: "arquivo {}", zh: "{} 文件", ext)),
                (t!("Категория", "Category", ja: "カテゴリ", pt: "Categoria", zh: "类别"), cat.label().to_string()),
                (t!("В", "In", ja: "場所", pt: "Em", zh: "位置"), parent_path),
            ]
        } else {
            [
                (t!("Файлы", "Files", ja: "ファイル", pt: "Arquivos", zh: "文件"), look::grouped(u64::from(fc))),
                (t!("Папки", "Folders", ja: "フォルダー", pt: "Pastas", zh: "文件夹"), look::grouped(u64::from(dc))),
                (t!("Основной тип", "Biggest type", ja: "最大の種類", pt: "Maior tipo", zh: "最大类型"), cat.label().to_string()),
            ]
        };
        for (k, val) in &facts {
            c.text(k, Rect::new(x, v.at(y), w, 15.1), font(12.5, 400), ui::T3, Align::Start);
            let vw = (w - c.measure(k, font(12.5, 400)).ceil() - 10.0).max(0.0);
            c.text_fit(val, Rect::new(x + w - vw, v.at(y), vw, 15.1), font(12.5, 400).tabular(), ui::T1, Align::End);
            y += 15.1 + 7.0;
        }
        y += 12.0 - 7.0;
        // the actions: Open and Show and Delete for an item, Show for the folder
        let acts: Vec<Act> = match focus {
            Some(fid) if is_file => vec![
                (t!("Показать", "Show", ja: "表示", pt: "Mostrar", zh: "显示"), look::ICON_FOLDER, A_SHOW, Some(fid), false, t!("Показать в файловом менеджере", "Show in the file manager", ja: "ファイルマネージャーで表示", pt: "Mostrar no gerenciador de arquivos", zh: "在文件管理器中显示")),
                (t!("Удалить…", "Delete…", ja: "削除…", pt: "Excluir…", zh: "删除…"), look::ICON_TRASH, A_DELETE, Some(fid), true, t!("Удалить (Del)", "Delete (Del)", ja: "削除 (Del)", pt: "Excluir (Del)", zh: "删除 (Del)")),
            ],
            Some(fid) => vec![
                (t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开"), look::ICON_OPEN, A_OPEN, Some(fid), false, t!("Открыть эту папку", "Open this folder", ja: "このフォルダーを開く", pt: "Abrir esta pasta", zh: "打开此文件夹")),
                (t!("Показать", "Show", ja: "表示", pt: "Mostrar", zh: "显示"), look::ICON_FOLDER, A_SHOW, Some(fid), false, t!("Показать в файловом менеджере", "Show in the file manager", ja: "ファイルマネージャーで表示", pt: "Mostrar no gerenciador de arquivos", zh: "在文件管理器中显示")),
                (t!("Удалить…", "Delete…", ja: "削除…", pt: "Excluir…", zh: "删除…"), look::ICON_TRASH, A_DELETE, Some(fid), true, t!("Удалить (Del)", "Delete (Del)", ja: "削除 (Del)", pt: "Excluir (Del)", zh: "删除 (Del)")),
            ],
            None => vec![(
                t!("Показать в файловом менеджере", "Show in file manager", ja: "ファイルマネージャーで表示", pt: "Mostrar no gerenciador de arquivos", zh: "在文件管理器中显示"),
                look::ICON_FOLDER,
                A_SHOW,
                None,
                false,
                t!("Открыть эту папку в файловом менеджере", "Open this folder in the file manager", ja: "このフォルダーをファイルマネージャーで開く", pt: "Abrir esta pasta no gerenciador de arquivos", zh: "在文件管理器中打开此文件夹"),
            )],
        };
        self.acts = acts.iter().map(|a| (a.2, a.3)).collect();
        let flex: Vec<f32> = acts.iter().map(|a| if acts.len() == 1 { 1.0 } else if a.4 { 1.2 } else { 1.0 }).collect();
        let room = w - 6.0 * (acts.len() as f32 - 1.0);
        let mut ax = x;
        for (k, ((label, icon, _, _, danger, tip), fl)) in acts.iter().zip(&flex).enumerate() {
            let bw = room * fl / flex.iter().sum::<f32>();
            let b = Rect::new(ax, v.at(y), bw, 32.0);
            let hot = f.focusable(ID_ACT + k as Id, b);
            f.hand();
            f.tip(*tip);
            if hot.focus {
                self.side_reveal = Some((ID_ACT + k as Id, y, 32.0));
            }
            c.transformed(b.cx(), b.cy(), 1.0 - 0.03 * hot.press, 0.0, 0.0, |c| {
                let (bg, ink) = if *danger {
                    (look::red_bg(), look::RED)
                } else if k == 0 {
                    (accent().alpha(0.22), ui::T1)
                } else {
                    (Rgba::white(0.07), ui::T1)
                };
                c.fill(b, 9.0, bg);
                if hot.hover > 0.0 {
                    c.fill(b, 9.0, Rgba::white(0.06 * hot.hover));
                }
                let lw = c.measure(label, font(12.5, 600)).ceil();
                let gx = b.cx() - (14.0 + 6.0 + lw) / 2.0;
                c.icon(icon, (gx + 7.0, b.cy()), 14.0, 2.0, ink, 0.0);
                c.text(label, Rect::new(gx + 20.0, b.y, lw + 4.0, b.h), font(12.5, 600), ink, Align::Start);
            });
            ring_focus(c, b, 9.0, hot.focus);
            ax += bw + 6.0;
        }
        y += 32.0;

        // the biggest inside: of the folder in focus, else of this one
        let inside = match focus.filter(|&fid| data.is_dir(fid)) {
            Some(fid) => data.largest(fid, 5),
            None => data.largest(cur, 5),
        };
        self.tops = inside.iter().map(|t| t.0).collect();
        if !inside.is_empty() {
            y += 18.0;
            c.fill(Rect::new(x, v.at(y), w, 1.0), 0.0, Rgba::white(0.07));
            y += 1.0 + 16.0;
            let title = match focus.filter(|&fid| data.is_dir(fid)) {
                Some(fid) => tf!("Крупнейшее в {}", "Biggest inside {}", ja: "{} 内の最大項目", pt: "Maiores em {}", zh: "{} 中最大的项目", data.name(fid)),
                None => t!("Крупнейшее здесь", "Biggest here", ja: "ここでの最大項目", pt: "Maiores aqui", zh: "此处最大项").to_string(),
            };
            c.text(&title, Rect::new(x, v.at(y), w, 14.5), font(12.0, 600), ui::T3, Align::Start);
            y += 14.5 + 4.0 + 4.0;
            let max = inside[0].1.max(1);
            for (k, (tid, bytes)) in inside.iter().enumerate() {
                let b = Rect::new(x - 6.0, v.at(y), w + 12.0, 36.0);
                let hot = f.focusable(ID_TOP + k as Id, b);
                f.hand();
                if hot.focus {
                    self.side_reveal = Some((ID_TOP + k as Id, y, 36.0));
                }
                c.fill(b, 8.0, Rgba::white(0.07 * hot.hover));
                ring_focus(c, b, 8.0, hot.focus);
                c.text_fit(data.name(*tid), Rect::new(x, b.y + 6.0, w - 70.0, 15.0), font(12.5, 500), ui::T1, Align::Start);
                c.text(&human(*bytes), Rect::new(x, b.y + 6.0, w, 15.0), font(12.5, 400).tabular(), ui::T2, Align::End);
                let bar = Rect::new(x, b.y + 6.0 + 15.0 + 5.0, w, 4.0);
                c.fill(bar, 2.0, Rgba::white(0.07));
                c.fill(Rect::new(bar.x, bar.y, bar.w * *bytes as f32 / max as f32, 4.0), 2.0, look::rgb(look::cat_color(data.category(*tid))));
                y += 36.0 + 4.0;
            }
            y -= 4.0;
        }
        y + 16.0
    }
}
