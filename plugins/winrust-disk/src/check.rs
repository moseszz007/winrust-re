//! `--bench` and `--selftest` of WinRust Disk: what a window of it costs on this machine, and whether it does what the design says,
//! on real windows put where nobody sees them, on made-up drives that never touch the machine (`demo::Fake`).
//!
//! * `--bench [open|hover|zoom|list|rest|memory|all]`, the form of the other windows' benchmark. `open` is the generic one (the time
//!   from `main` to the first frame committed, the window as a user gets it: scanning, and then with a made-up drive in it); `hover`
//!   sweeps the pointer over the map (61 tiles as the design has them, and 300), `zoom` goes into a folder and out of it, `list`
//!   scrolls the 300 items of a folder, `rest` counts the frames in 3 s of nothing, `memory` makes a drive of a million records and
//!   says what it takes.
//! * `--selftest disk`: pointer, click, keys and messages through the window's procedure: the three window buttons, the tiles, the
//!   menu, the dialog (nothing is deleted unless it is confirmed), the toast and its Undo, the card of "Needs administrator" (and
//!   that nothing asks Windows for them), the drives, 0 frames at rest, and no growth over 30 openings of a menu and a dialog.
use std::{sync::Arc, time::Instant};

use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP};
use winrust_common::{t, tf};
use winrust_ui::{
    anim::now_ms,
    frame::{Id, Mods, WIN_CLOSE, WIN_MAX, WIN_MIN},
    gfx,
    probe::{self, Options},
    selftest::memory_now,
};

use crate::{
    app::*,
    delete::How,
    demo::{self, scanned, Fake},
};

pub fn cli(args: &[String]) -> Option<i32> {
    let after = |f: &str| args.iter().position(|a| a == f).map(|i| &args[i + 1..]);
    if after("--bench").is_some_and(|r| matches!(r.first().map(String::as_str), Some("open1"))) {
        return None; // a child of the generic `open`
    }
    if after("--bench").is_some() || after("--selftest").is_some() {
        // the devices want COM, as the renderers' command line makes it; and dark is what the benchmarks measure
        // SAFETY: COM for this thread, once.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        winrust_common::style::set_light(false);
    }
    if let Some(rest) = after("--bench") {
        let what = rest.first().map_or("all", String::as_str);
        return match what {
            "hover" | "zoom" | "list" | "rest" | "memory" | "all" => Some(bench(what)),
            // `open` and the others are the generic ones: they start the exe again with `open1`
            _ => None,
        };
    }
    after("--selftest").and_then(|rest| match rest.first().map(String::as_str) {
        // the generic checks of the host click the items of the demo window by number; these are Disk's own
        None | Some("disk" | "window" | "memory") => Some(selftest()),
        _ => None,
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// the windows of both

fn opts(class: &'static str, scale: f32) -> Options {
    Options { class, size: (2560.0 / scale, 1440.0 / scale), icon: 0, place_file: None }
}

fn system_scale() -> f32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.0 }
}

fn make(app: Disk, class: &'static str, scale: f32) -> Option<isize> {
    let hwnd = probe::make(Box::new(app), &opts(class, scale), gfx::compose_windows(), (-5000, -5000))?;
    probe::show_off_screen(hwnd);
    probe::pump(400);
    Some(hwnd)
}

fn centre(hwnd: isize, id: Id) -> Option<(f32, f32)> {
    probe::with_core(hwnd, |c| c.hits().get(id).map(|h| (h.r.cx(), h.r.cy()))).flatten()
}

fn has(hwnd: isize, id: Id) -> bool {
    probe::with_core(hwnd, |c| c.hits().get(id).is_some()).unwrap_or(false)
}

fn size(hwnd: isize) -> (f32, f32) {
    probe::with_core(hwnd, |c| c.size).unwrap_or((1.0, 1.0))
}

/// A message of the mouse, through the window's procedure.
fn mouse(hwnd: isize, msg: u32, x: f32, y: f32) {
    let wp = match msg {
        WM_LBUTTONDOWN => 1,
        WM_RBUTTONDOWN => 2,
        _ => 0,
    };
    probe::send(hwnd, msg, wp, probe::mouse_lparam(hwnd, x, y));
}

fn key(hwnd: isize, vk: u32) {
    probe::send(hwnd, WM_KEYDOWN, vk as usize, 0);
    probe::pump(30);
}

fn click_at(hwnd: isize, x: f32, y: f32, right: bool) {
    mouse(hwnd, WM_MOUSEMOVE, x, y);
    mouse(hwnd, if right { WM_RBUTTONDOWN } else { WM_LBUTTONDOWN }, x, y);
    mouse(hwnd, if right { WM_RBUTTONUP } else { WM_LBUTTONUP }, x, y);
    probe::pump(30);
}

fn click_id(hwnd: isize, id: Id, right: bool) {
    if let Some((x, y)) = centre(hwnd, id) {
        click_at(hwnd, x, y, right);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// --bench

fn stats(v: &mut [f64]) -> (f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    v.sort_by(f64::total_cmp);
    (v.iter().sum::<f64>() / v.len() as f64, v[(v.len() * 95).div_ceil(100) - 1], v[v.len() - 1])
}

fn report(name: &str, spent: &[(f64, f64, f64)], gpu: &mut [f64]) {
    let col = |f: fn(&(f64, f64, f64)) -> f64| spent.iter().map(f).collect::<Vec<f64>>();
    let (mut a, mut b, mut c) = (col(|s| s.0), col(|s| s.1), col(|s| s.2));
    let mut t: Vec<f64> = spent.iter().map(|s| s.0 + s.1 + s.2).collect();
    let (a, b, c, t, g) = (stats(&mut a), stats(&mut b), stats(&mut c), stats(&mut t), stats(gpu));
    let (ws, private) = memory_now();
    let frames = tf!("({} кадров)", "({} frames)", ja: "({} フレーム)", pt: "({} quadros)", zh: "（{} 帧）", spent.len());
    println!(
        "{name:17}| {:6.3} {:6.3} {:7.3} | {:6.3} {:6.3} {:7.3} | {:6.3} {:6.3} {:7.3} | {:6.3} {:6.3} {:7.3} | {:6.3} {:6.3} {:7.3} | {ws:4.0} {private:4.0}   {frames}",
        a.0, a.1, a.2, b.0, b.1, b.2, c.0, c.1, c.2, t.0, t.1, t.2, g.0, g.1, g.2
    );
}

/// `n` steps, each one `f` and the frame it makes, timed as the other windows' benchmark times them.
fn step(hwnd: isize, label: &str, n: usize, mut f: impl FnMut(usize)) {
    probe::pump(300); // what the last scenario left moving settles
    probe::timing(hwnd, true);
    let mut gpu = Vec::with_capacity(n);
    for i in 0..n {
        f(i);
        probe::frame(hwnd);
        gpu.push(gfx::gpu_wait().as_secs_f64() * 1000.0);
    }
    let spent = probe::timing(hwnd, false);
    report(label, &spent, &mut gpu);
}

/// Points over the map that jump from tile to tile.
fn sweep(map: (f32, f32, f32, f32)) -> Vec<(f32, f32)> {
    (0..300).map(|i| (map.0 + 12.0 + (i * 37 % 1000) as f32 * (map.2 - 24.0) / 1000.0, map.1 + 12.0 + (i * 53 % 1000) as f32 * (map.3 - 24.0) / 1000.0)).collect()
}

fn bench(what: &str) -> i32 {
    let all = what == "all";
    let composed = gfx::compose_windows();
    let kind = if composed {
        t!("составные", "composed", ja: "合成", pt: "compostas", zh: "合成")
    } else {
        t!("слоистые", "layered", ja: "レイヤー", pt: "em camadas", zh: "分层")
    };
    println!(
        "{}",
        tf!(
            "{} окна; мс на кадр, среднее / p95 / макс; память в МБ: рабочее множество, приватная",
            "{} windows; ms per frame, mean / p95 / max; memory in MB: working set, private",
            ja: "{} ウィンドウ; 1 フレームあたり ms、平均 / p95 / 最大; メモリ MB: ワーキング セット、プライベート",
            pt: "{} janelas; ms por quadro, média / p95 / máx; memória em MB: conjunto de trabalho, privada",
            zh: "{} 个窗口；每帧毫秒数，平均 / p95 / 最大；内存 MB：工作集、专用",
            kind
        )
    );
    if all {
        // the generic start: from `main` to the first frame committed, as a user gets it (a scan under way), and with a drive in it
        // SAFETY: set before the child processes the benchmark starts are made, which read it; nothing else runs yet.
        unsafe { std::env::set_var("WINRUST_DISK_DEMO", "scan") };
        println!("{}", t!("запуск во время сканирования:", "start while the scan runs:", ja: "スキャン中の起動:", pt: "início enquanto a verificação roda:", zh: "扫描进行时的启动："));
        winrust_ui::bench::run(&["open".to_string()], demo::demo);
        // SAFETY: as above.
        unsafe { std::env::set_var("WINRUST_DISK_DEMO", "drive-map") };
        println!("{}", t!("запуск с просканированным диском:", "start with a scanned drive:", ja: "スキャン済みドライブでの起動:", pt: "início com unidade verificada:", zh: "已扫描驱动器的启动："));
        winrust_ui::bench::run(&["open".to_string()], demo::demo);
    }
    println!(
        "{}",
        t!(
            "сценарий         | encode  средн.  p95     макс. |    end  средн.  p95     макс. | present средн.  p95     макс. |  total  средн.  p95     макс. |    gpu  средн.  p95     макс. |   ws priv",
            "scenario         | encode  mean    p95     max |    end  mean    p95     max | present mean    p95     max |  total  mean    p95     max |    gpu  mean    p95     max |   ws priv",
            ja: "シナリオ         | encode  平均    p95     最大 |    end  平均    p95     最大 | present 平均    p95     最大 |  total  平均    p95     最大 |    gpu  平均    p95     最大 |   ws priv",
            pt: "cenário          | encode  méd.    p95     máx. |    end  méd.    p95     máx. | present méd.    p95     máx. |  total  méd.    p95     máx. |    gpu  méd.    p95     máx. |   ws priv",
            zh: "场景             | encode  平均    p95     最大 |    end  平均    p95     最大 | present 平均    p95     最大 |  total  平均    p95     最大 |    gpu  平均    p95     最大 |   ws priv"
        )
    );
    let scale = system_scale();
    if all || what == "hover" || what == "zoom" || what == "rest" {
        let Some(hwnd) = make(demo::state_of("drive-map"), "winrust_disk_bench", scale) else { return 1 };
        let (w, h) = size(hwnd);
        let map = (16.0, 104.0, w - 340.0, h - 148.0);
        if all || what == "hover" {
            // the pointer jumps from tile to tile over the 61 tiles of a level, then runs over the legend and the panel
            let pts = sweep(map);
            let hover_map = tf!("наведение на карту ({})", "hover map ({})", ja: "マップにホバー ({})", pt: "passar sobre o mapa ({})", zh: "悬停地图（{}）", 61);
            step(hwnd, &hover_map, pts.len(), |i| {
                probe::with_core(hwnd, |c| c.pointer_move(pts[i].0, pts[i].1, now_ms()));
            });
            let side: Vec<(f32, f32)> = (0..150).map(|i| (w - 300.0 + (i * 7 % 260) as f32, 140.0 + (i * 11 % 560) as f32)).collect();
            step(hwnd, t!("наведение на панель", "hover panel", ja: "パネルにホバー", pt: "passar sobre o painel", zh: "悬停面板"), side.len(), |i| {
                probe::with_core(hwnd, |c| c.pointer_move(side[i].0, side[i].1, now_ms()));
            });
        }
        if all || what == "zoom" {
            // a click on the biggest folder: the new level grows out of its tile; then Backspace: it shrinks back into it
            let zoom_in = tf!("приближение ({})", "zoom in ({})", ja: "ズームイン ({})", pt: "zoom in ({})", zh: "放大（{}）", 61);
            step(hwnd, &zoom_in, 60, |i| {
                if i == 0 {
                    click_id(hwnd, ID_TILE, false);
                }
            });
            probe::pump(600);
            let zoom_out = tf!("отдаление ({})", "zoom out ({})", ja: "ズームアウト ({})", pt: "zoom out ({})", zh: "缩小（{}）", 61);
            step(hwnd, &zoom_out, 60, |i| {
                if i == 0 {
                    probe::with_core(hwnd, |c| c.key(0x08, Mods::default(), false, now_ms()));
                }
            });
            probe::pump(600);
        }
        if all || what == "rest" {
            probe::pump(800);
            let n = probe::frames(hwnd);
            probe::pump(3000);
            let m = probe::frames(hwnd);
            let (ws, pv) = memory_now();
            let mark = if m == n {
                t!("(ок)", "(ok)", ja: "(OK)", pt: "(ok)", zh: "（正常）")
            } else {
                t!("(НЕ НОЛЬ)", "(NOT ZERO)", ja: "(ゼロではない)", pt: "(NÃO ZERO)", zh: "（非零）")
            };
            println!(
                "{}",
                tf!(
                    "покой           | {} кадров за 3 с в покое {} | {} {}",
                    "rest             | {} frames in 3 s at rest {} | {} {}",
                    ja: "rest             | 3 秒の静止中に {} フレーム {} | {} {}",
                    pt: "repouso          | {} quadros em 3 s em repouso {} | {} {}",
                    zh: "静止             | 静止 3 秒内 {} 帧 {} | {} {}",
                    m - n,
                    mark,
                    format!("{ws:4.0}"),
                    format!("{pv:4.0}")
                )
            );
        }
        probe::destroy(hwnd);
    }
    if all || what == "hover" || what == "zoom" || what == "list" {
        // a folder of 400 items: 300 tiles on the map, 300 rows in the list
        let Some(hwnd) = make(demo::dense(400), "winrust_disk_bench_dense", scale) else { return 1 };
        let (w, h) = size(hwnd);
        let map = (16.0, 104.0, w - 340.0, h - 148.0);
        if all || what == "hover" {
            let pts = sweep(map);
            let hover_map = tf!("наведение на карту ({})", "hover map ({})", ja: "マップにホバー ({})", pt: "passar sobre o mapa ({})", zh: "悬停地图（{}）", 301);
            step(hwnd, &hover_map, pts.len(), |i| {
                probe::with_core(hwnd, |c| c.pointer_move(pts[i].0, pts[i].1, now_ms()));
            });
        }
        if all || what == "zoom" {
            let zoom_in = tf!("приближение ({})", "zoom in ({})", ja: "ズームイン ({})", pt: "zoom in ({})", zh: "放大（{}）", 301);
            step(hwnd, &zoom_in, 60, |i| {
                if i == 0 {
                    click_id(hwnd, ID_TILE, false);
                }
            });
            probe::pump(600);
            probe::with_core(hwnd, |c| c.key(0x08, Mods::default(), false, now_ms()));
            probe::pump(700);
        }
        if all || what == "list" {
            click_id(hwnd, ID_VIEW + 1, false);
            probe::pump(300);
            let (px, py) = (map.0 + map.2 / 2.0, map.1 + map.3 / 2.0);
            let scroll_list = tf!("прокрутка списка ({})", "scroll list ({})", ja: "リストをスクロール ({})", pt: "rolar lista ({})", zh: "滚动列表（{}）", 300);
            step(hwnd, &scroll_list, 300, |i| {
                probe::with_core(hwnd, |c| {
                    c.pointer_move(px, py, now_ms());
                    c.wheel(0.0, if (i / 60) % 2 == 0 { -0.35 } else { 0.35 }, Mods::default(), now_ms());
                });
            });
            step(hwnd, t!("наведение на строки списка", "hover list rows", ja: "リスト行にホバー", pt: "passar sobre linhas da lista", zh: "悬停列表行"), 150, |i| {
                probe::with_core(hwnd, |c| c.pointer_move(px, map.1 + 50.0 + (i * 7 % 500) as f32, now_ms()));
            });
        }
        probe::destroy(hwnd);
    }
    if all || what == "memory" {
        memory_of_a_million();
    }
    0
}

/// A drive of a million records, as a scan of a big drive would give: what it takes to hold, to classify and to lay out.
fn memory_of_a_million() {
    let (ws0, pv0) = memory_now();
    let t = Instant::now();
    let data = demo::synthetic(1_000_000);
    let (ws1, pv1) = memory_now();
    println!(
        "{}",
        tf!(
            "memory           | {} записей прочитано в дерево и классифицировано за {} с: на {} МБ больше приватных байт ({} -> {}), рабочее множество {} -> {}",
            "memory           | {} records read into the tree and classified in {} s: {} MB more private bytes ({} -> {}), working set {} -> {}",
            ja: "memory           | {} 件のレコードをツリーに読み込み {} 秒で分類: プライベート バイトが {} MB 増加 ({} -> {})、ワーキング セット {} -> {}",
            pt: "memory           | {} registros lidos na árvore e classificados em {} s: {} MB a mais de bytes privados ({} -> {}), conjunto de trabalho {} -> {}",
            zh: "memory           | 读取并分类到树中的记录 {} 条，耗时 {} 秒：专用字节增加 {} MB（{} -> {}），工作集 {} -> {}",
            data.tree.recs.len(),
            format!("{:.2}", t.elapsed().as_secs_f64()),
            format!("{:.0}", pv1 - pv0),
            format!("{pv0:.0}"),
            format!("{pv1:.0}"),
            format!("{ws0:.0}"),
            format!("{ws1:.0}")
        )
    );
    let t = Instant::now();
    let l = crate::layout::Layout::build(&data, 1, winrust_common::mft::ROOT, (820.0, 592.0), crate::layout::MAX_TILES);
    let root = t.elapsed().as_secs_f64() * 1000.0;
    // the biggest folder of the biggest folder: a level a click away
    let t = Instant::now();
    let inner = l.tiles.iter().find(|x| x.dir).map_or(0, |x| x.id);
    let l2 = crate::layout::Layout::build(&data, 1, inner, (820.0, 592.0), crate::layout::MAX_TILES);
    println!(
        "{}",
        tf!(
            "memory           | первый уровень ({} плиток, {} подплиток) разложен за {} мс, следующий ({} плиток) за {} мс",
            "memory           | the first level ({} tiles, {} sub-tiles) is laid out in {} ms, the next ({} tiles) in {} ms",
            ja: "memory           | 最初のレベル ({} タイル、{} サブタイル) は {} ms、次 ({} タイル) は {} ms で配置",
            pt: "memory           | o primeiro nível ({} blocos, {} sub-blocos) é distribuído em {} ms, o próximo ({} blocos) em {} ms",
            zh: "memory           | 第一层（{} 个瓦片，{} 个子瓦片）布局耗时 {} 毫秒，下一层（{} 个瓦片）耗时 {} 毫秒",
            l.tiles.len(),
            l.tiles.iter().map(|t| t.subs.len()).sum::<usize>(),
            format!("{root:.1}"),
            l2.tiles.len(),
            format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0)
        )
    );
    let mut data = data;
    let t = Instant::now();
    let gone = data.remove(inner);
    println!(
        "{}",
        tf!(
            "memory           | самая большая папка ({}) убрана из итогов за {} мс",
            "memory           | the biggest folder ({}) taken off the totals in {} ms",
            ja: "memory           | 最大のフォルダー ({}) を合計から除外: {} ms",
            pt: "memory           | a maior pasta ({}) removida dos totais em {} ms",
            zh: "memory           | 最大的文件夹（{}）从总计中移除，耗时 {} 毫秒",
            gone.map_or_else(|| "-".to_string(), |g| crate::look::human(g.size())),
            format!("{:.1}", t.elapsed().as_secs_f64() * 1000.0)
        )
    );
}

// ---------------------------------------------------------------------------------------------------------------------
// --selftest

struct Report(i32);

impl Report {
    fn check(&mut self, ok: bool, what: &str) {
        let mark = if ok {
            t!("верно", "ok   ", ja: "OK   ", pt: "ok   ", zh: "正常 ")
        } else {
            t!("ОШИБКА", "WRONG", ja: "エラー", pt: "ERRO", zh: "错误")
        };
        println!("{mark} {what}");
        self.0 += i32::from(!ok);
    }
}

const HT_CLIENT: isize = 1;
const HT_CAPTION: isize = 2;
const HT_MAXBUTTON: isize = 9;
const HT_TOP: isize = 12;

/// The first folder of the level asked about in the menu of its tile and chosen: the Down keys walk Open, Show, Copy path, Delete…
/// (the header and the separator are skipped), Enter chooses the last. Nothing else is chosen on the way, so nothing is copied.
fn delete_through_menu(hwnd: isize) {
    click_id(hwnd, ID_TILE, true);
    for _ in 0..4 {
        key(hwnd, 0x28);
    }
    key(hwnd, 0x0D);
}

fn tiles(hwnd: isize) -> usize {
    (0..12).filter(|k| has(hwnd, ID_TILE + k)).count()
}

fn selftest() -> i32 {
    let mut rep = Report(0);
    let composed = gfx::compose_windows();
    let kind = if composed {
        t!("составное", "a composed", ja: "合成", pt: "composta", zh: "合成")
    } else {
        t!("слоистое", "a layered", ja: "レイヤー", pt: "em camadas", zh: "分层")
    };
    println!(
        "{}",
        tf!(
            "Самопроверка WinRust Disk: {} окно, вне экрана, на вымышленных дисках; диск не читается, ничего не удаляется, права не запрашиваются",
            "WinRust Disk self-test: {} window, off the screen, on made-up drives; no drive is read, nothing is deleted, nothing asks for rights",
            ja: "WinRust Disk セルフテスト: {} ウィンドウ、画面外、架空のドライブ上。ドライブは読み取られず、何も削除されず、権限も要求されません",
            pt: "Autoteste do WinRust Disk: janela {}, fora da tela, em unidades fictícias; nenhuma unidade é lida, nada é excluído, nada pede direitos",
            zh: "WinRust Disk 自检：{}窗口，屏幕外，使用虚构驱动器；不读取驱动器，不删除任何内容，不请求权限",
            kind
        )
    );
    let fake = Arc::new(Fake::new(true));
    let o = |class| Options { class, size: (1160.0, 740.0), icon: 0, place_file: None };
    let Some(hwnd) = probe::make(Box::new(scanned(fake.clone(), 'C')), &o("winrust_disk_selftest"), composed, (-5000, -5000)) else {
        rep.check(false, t!("окно можно создать", "the window can be made", ja: "ウィンドウを作成できる", pt: "a janela pode ser criada", zh: "可以创建窗口"));
        return 1;
    };
    probe::show_off_screen(hwnd);
    probe::pump(500);
    rep.check(probe::frames(hwnd) >= 1, t!("первый кадр нарисован", "the first frame is drawn", ja: "最初のフレームが描画される", pt: "o primeiro quadro é desenhado", zh: "已绘制第一帧"));

    // the caption: Windows' questions
    let (w, _) = size(hwnd);
    let (mx, my) = centre(hwnd, WIN_MAX).unwrap_or((-1.0, -1.0));
    let (nx, ny) = centre(hwnd, WIN_MIN).unwrap_or((-1.0, -1.0));
    let (cx, cy) = centre(hwnd, WIN_CLOSE).unwrap_or((-1.0, -1.0));
    rep.check(mx > nx && cx > mx && my > 0.0, t!("три кнопки окна на месте, слева направо: свернуть, развернуть, закрыть", "the window's three buttons are there, left to right: min, max, close", ja: "ウィンドウの 3 つのボタンが左から右に並んでいる: 最小化、最大化、閉じる", pt: "os três botões da janela estão lá, da esquerda para a direita: minimizar, maximizar, fechar", zh: "窗口的三个按钮都在，从左到右：最小化、最大化、关闭"));
    rep.check(probe::nc_hit(hwnd, mx, my) == HT_MAXBUTTON, t!("над кнопкой развёртывания: HTMAXBUTTON (Snap Layouts)", "over the maximize button: HTMAXBUTTON (Snap Layouts)", ja: "最大化ボタンの上: HTMAXBUTTON (スナップ レイアウト)", pt: "sobre o botão maximizar: HTMAXBUTTON (Snap Layouts)", zh: "在最大化按钮上：HTMAXBUTTON（贴靠布局）"));
    rep.check(probe::nc_hit(hwnd, nx, ny) == HT_CLIENT && probe::nc_hit(hwnd, cx, cy) == HT_CLIENT, t!("над свернуть и закрыть: клиентская область", "over minimize and close: the client's", ja: "最小化と閉じるの上: クライアント領域", pt: "sobre minimizar e fechar: a do cliente", zh: "在最小化和关闭按钮上：客户端区域"));
    rep.check(probe::nc_hit(hwnd, w - 310.0, 28.0) == HT_CAPTION, t!("пустая часть строки заголовка 56 DIP: HTCAPTION", "the empty part of the 56 DIP title bar: HTCAPTION", ja: "56 DIP タイトル バーの空き部分: HTCAPTION", pt: "a parte vazia da barra de título de 56 DIP: HTCAPTION", zh: "56 DIP 标题栏的空白部分：HTCAPTION"));
    rep.check(centre(hwnd, ID_DRIVE).is_some_and(|(x, y)| probe::nc_hit(hwnd, x, y) == HT_CLIENT), t!("над диском: клиентская область, не заголовок", "over a drive: the client's, not the caption", ja: "ドライブの上: キャプションではなくクライアント領域", pt: "sobre uma unidade: a do cliente, não a legenda", zh: "在驱动器上：客户端区域，而不是标题栏"));
    rep.check(probe::nc_hit(hwnd, 400.0, 2.0) == HT_TOP && probe::nc_hit(hwnd, 400.0, 300.0) == HT_CLIENT, t!("верхний край — HTTOP, карта — клиентская область", "the top edge is HTTOP, the map the client's", ja: "上端は HTTOP、マップはクライアント領域", pt: "a borda superior é HTTOP, o mapa é do cliente", zh: "顶部边缘为 HTTOP，地图为客户端区域"));

    // the map: hover, a folder, the way back
    rep.check(has(hwnd, ID_TILE) && has(hwnd, ID_DRIVE + 2) && has(hwnd, ID_LEGEND) && has(hwnd, ID_TOP), t!("плитки, диски, легенда и «Крупнейшее здесь» названы", "the tiles, the drives, the legend and Biggest here are named", ja: "タイル、ドライブ、凡例、ここでの最大項目が命名されている", pt: "os blocos, as unidades, a legenda e Maiores aqui estão nomeados", zh: "已命名瓦片、驱动器、图例和“此处最大项”"));
    if let Some((x, y)) = centre(hwnd, ID_TILE) {
        mouse(hwnd, WM_MOUSEMOVE, x, y);
        rep.check(probe::with_core(hwnd, |c| c.hover) == Some(Some(ID_TILE)), t!("WM_MOUSEMOVE над плиткой наводит на неё курсор", "WM_MOUSEMOVE over a tile hovers it", ja: "タイル上の WM_MOUSEMOVE でホバーする", pt: "WM_MOUSEMOVE sobre um bloco o destaca", zh: "在瓦片上 WM_MOUSEMOVE 会悬停它"));
    }
    click_id(hwnd, ID_TILE, false);
    probe::pump(600);
    rep.check(has(hwnd, ID_CRUMB + 1) && !has(hwnd, ID_CRUMB + 2), t!("клик по самой большой папке входит в неё (в пути появляется вторая крошка)", "a click on the biggest folder goes into it (the path has a second crumb)", ja: "最大のフォルダーをクリックすると中に入る（パスに 2 つ目のパンくずができる）", pt: "um clique na maior pasta entra nela (o caminho ganha uma segunda migalha)", zh: "点击最大的文件夹会进入它（路径中出现第二个面包屑）"));
    key(hwnd, 0x08);
    probe::pump(600);
    rep.check(!has(hwnd, ID_CRUMB + 1), t!("Backspace выходит из неё", "Backspace comes out of it", ja: "Backspace で戻る", pt: "Backspace sai dela", zh: "Backspace 返回上一级"));
    click_id(hwnd, ID_VIEW + 1, false);
    rep.check(has(hwnd, ID_COLS) && has(hwnd, ID_LIST + 2), t!("Список: заголовок и строки названы", "List: the header and the rows are named", ja: "リスト: ヘッダーと行が命名されている", pt: "Lista: o cabeçalho e as linhas estão nomeados", zh: "列表：已命名表头和行"));
    click_id(hwnd, ID_VIEW, false);
    probe::pump(100);
    rep.check(!has(hwnd, ID_COLS) && has(hwnd, ID_TILE), t!("Карта: плитки на месте", "Map: the tiles are back", ja: "マップ: タイルが戻っている", pt: "Mapa: os blocos estão de volta", zh: "地图：瓦片已恢复"));

    // the menu
    click_id(hwnd, ID_TILE + 1, true);
    rep.check(probe::with_core(hwnd, |c| c.ov.modal()) == Some(true), t!("правая кнопка над плиткой открывает меню", "the right button over a tile opens the menu", ja: "タイル上で右クリックするとメニューが開く", pt: "o botão direito sobre um bloco abre o menu", zh: "在瓦片上右键会打开菜单"));
    key(hwnd, 0x1B);
    rep.check(probe::with_core(hwnd, |c| c.ov.modal()) == Some(false), t!("Esc закрывает его", "Esc closes it", ja: "Esc で閉じる", pt: "Esc fecha o menu", zh: "Esc 关闭它"));

    // delete: the dialog, and what only its confirmation does
    click_id(hwnd, ID_TILE + 1, false); // Games
    probe::pump(600);
    let in_games = tiles(hwnd);
    rep.check(in_games == 3, &tf!("в Games три плитки ({})", "Games has its three tiles ({})", ja: "Games には 3 つのタイルがある ({})", pt: "Games tem seus três blocos ({})", zh: "Games 有三个瓦片（{}）", in_games));
    let no_deletes = || fake.log.lock().is_ok_and(|l| l.deletes.is_empty());
    delete_through_menu(hwnd);
    rep.check(has(hwnd, ID_DLG_OK) && has(hwnd, ID_DLG_CANCEL), t!("«Удалить…» в меню открывает диалог с его кнопками", "Delete… in the menu opens the dialog, with its buttons", ja: "メニューの「削除…」でダイアログとそのボタンが開く", pt: "Excluir… no menu abre o diálogo, com seus botões", zh: "菜单中的“删除…”会打开对话框及其按钮"));
    rep.check(no_deletes(), t!("... и ничего не удалено", "... and has deleted nothing", ja: "... そして何も削除されていない", pt: "... e nada foi excluído", zh: "……并且没有删除任何内容"));
    key(hwnd, 0x1B);
    rep.check(!has(hwnd, ID_DLG_OK), t!("Esc — это Отмена", "Esc is Cancel", ja: "Esc はキャンセル", pt: "Esc é Cancelar", zh: "Esc 即取消"));
    delete_through_menu(hwnd);
    click_id(hwnd, ID_DLG_SCRIM + 1, false);
    rep.check(has(hwnd, ID_DLG_OK), t!("клик по карточке диалога не считается кликом по затемнению", "a click on the card of the dialog is not a click on the scrim", ja: "ダイアログのカードへのクリックはスクリムへのクリックではない", pt: "um clique no cartão do diálogo não é um clique no fundo", zh: "点击对话框卡片不算点击遮罩"));
    click_id(hwnd, ID_DLG_CANCEL, false);
    rep.check(!has(hwnd, ID_DLG_OK) && no_deletes(), t!("Отмена: ничего не удалено", "Cancel: nothing deleted", ja: "キャンセル: 何も削除されていない", pt: "Cancelar: nada excluído", zh: "取消：未删除任何内容"));
    delete_through_menu(hwnd);
    click_id(hwnd, ID_DLG_OPT, false);
    click_id(hwnd, ID_DLG_OK, false);
    probe::pump(300);
    {
        let log = fake.log.lock().unwrap();
        rep.check(
            log.deletes.len() == 1 && log.deletes[0].1 == How::Permanently && log.deletes[0].2 && log.deletes[0].0[0].ends_with("Call of Duty"),
            t!("«Удалить навсегда» + «Удалить»: один вызов, подтверждённый, для запрошенной папки", "\"Delete permanently\" + Delete: one call, confirmed, for the folder asked about", ja: "「完全に削除」+「削除」: 要求したフォルダーに対して 1 回だけ確認済みで呼ばれる", pt: "\"Excluir permanentemente\" + Excluir: uma chamada, confirmada, para a pasta solicitada", zh: "“永久删除”+“删除”：针对所请求的文件夹进行一次已确认的调用"),
        );
    }
    rep.check(tiles(hwnd) == in_games - 1, t!("... и плитка исчезла с карты", "... and the tile is gone from the map", ja: "... そしてタイルがマップから消える", pt: "... e o bloco sumiu do mapa", zh: "……并且瓦片从地图上消失"));
    probe::pump(700);

    // to the Recycle Bin, with Undo
    delete_through_menu(hwnd);
    click_id(hwnd, ID_DLG_OK, false);
    probe::pump(700);
    rep.check(has(hwnd, ID_TOAST_UNDO), t!("в Корзину: у уведомления есть «Отменить»", "to the Recycle Bin: the toast has Undo", ja: "ごみ箱へ: トーストに「元に戻す」がある", pt: "para a Lixeira: o aviso tem Desfazer", zh: "移至回收站：提示中有“撤销”"));
    rep.check(fake.log.lock().is_ok_and(|l| l.deletes.len() == 1), t!("... и пока ничего не отправлено", "... and nothing was sent yet", ja: "... そしてまだ何も送られていない", pt: "... e nada foi enviado ainda", zh: "……并且尚未发送任何内容"));
    click_id(hwnd, ID_TOAST_UNDO, false);
    probe::pump(300);
    rep.check(tiles(hwnd) == in_games - 1 && !has(hwnd, ID_TOAST_UNDO), t!("Отмена: оно снова на карте, а уведомление исчезло", "Undo: it is on the map again and the toast is gone", ja: "元に戻す: 再びマップ上に戻り、トーストは消える", pt: "Desfazer: está no mapa de novo e o aviso sumiu", zh: "撤销：它重新出现在地图上，提示消失"));
    // and without it: the bin gets it when the toast has run
    delete_through_menu(hwnd);
    click_id(hwnd, ID_DLG_OK, false);
    probe::pump(5800);
    rep.check(fake.log.lock().is_ok_and(|l| l.deletes.len() == 2 && l.deletes[1].1 == How::RecycleBin && l.deletes[1].2), t!("после уведомления (5 с) в Корзину отправлено, подтверждено", "after the toast (5 s) the Recycle Bin is sent it, confirmed", ja: "トースト (5 秒) の後、確認済みでごみ箱に送られる", pt: "após o aviso (5 s), é enviado para a Lixeira, confirmado", zh: "提示（5 秒）后发送到回收站，已确认"));

    // the drives
    key(hwnd, 0x09);
    probe::pump(300);
    rep.check(fake.log.lock().is_ok_and(|l| l.scans == vec![('D', false)]), t!("Tab: следующий диск читается быстрым способом (NTFS)", "Tab: the next drive is read, the fast way (NTFS)", ja: "Tab: 次のドライブが高速方式 (NTFS) で読み取られる", pt: "Tab: a próxima unidade é lida, do jeito rápido (NTFS)", zh: "Tab：下一个驱动器以快速方式（NTFS）读取"));
    key(hwnd, 0x09);
    probe::pump(300);
    rep.check(fake.log.lock().is_ok_and(|l| l.scans.len() == 1) && has(hwnd, ID_BLOCK_RUN), t!("Tab снова: E: — exFAT: карточка, и без сканирования", "Tab again: E: is exFAT: a card, and no scan", ja: "Tab をもう一度: E: は exFAT: カードなのでスキャンしない", pt: "Tab novamente: E: é exFAT: um cartão, e sem verificação", zh: "再次 Tab：E: 是 exFAT：存储卡，不扫描"));

    // rest
    probe::pump(900);
    let n = probe::frames(hwnd);
    probe::pump(2500);
    let m = probe::frames(hwnd);
    rep.check(m == n, &tf!("в покое: {} кадров за 2,5 с", "at rest: {} frames in 2.5 s", ja: "静止時: 2.5 秒間に {} フレーム", pt: "em repouso: {} quadros em 2,5 s", zh: "静止时：2.5 秒内 {} 帧", m - n));
    probe::destroy(hwnd);

    // no rights: the card, and what the buttons ask of the machine
    let poor = Arc::new(Fake::new(false));
    if let Some(h2) = probe::make(Box::new(scanned(poor.clone(), 'C')), &o("winrust_disk_selftest_user"), composed, (-5000, -5000)) {
        rep.check(has(h2, ID_BLOCK_RUN) && has(h2, ID_BLOCK_ALT) && !has(h2, ID_TILE), t!("без прав администратора: карточка и никакой карты под ней", "without administrator rights: the card, and no map under it", ja: "管理者権限なし: カードが表示され、その下にマップはない", pt: "sem direitos de administrador: o cartão, e nenhum mapa abaixo dele", zh: "没有管理员权限：显示卡片，其下没有地图"));
        click_id(h2, ID_BLOCK_RUN, false);
        rep.check(poor.log.lock().is_ok_and(|l| l.elevations == vec!['C']), t!("«Перезапустить от имени администратора» один раз спрашивает систему (здесь подделка: без запроса)", "\"Restart as administrator\" asks the machine (here a fake: no prompt) once", ja: "「管理者として再起動」は 1 回だけシステムに問い合わせる（ここでは偽物: プロンプトなし）", pt: "\"Reiniciar como administrador\" pergunta à máquina (aqui uma falsificação: sem prompt) uma vez", zh: "“以管理员身份重新启动”向系统请求一次（此处为模拟：无提示）"));
        rep.check(poor.log.lock().is_ok_and(|l| l.scans.is_empty()), t!("... и ничего не прочитано", "... and nothing was read", ja: "... そして何も読み取られていない", pt: "... e nada foi lido", zh: "……并且没有读取任何内容"));
        click_id(h2, ID_BLOCK_ALT, false);
        probe::pump(300);
        rep.check(poor.log.lock().is_ok_and(|l| l.scans == vec![('C', true)]) && has(h2, ID_TILE), t!("«Просканировать медленно»: медленное сканирование и карта", "\"Scan slowly instead\": a slow scan, and the map", ja: "「代わりに低速でスキャン」: 低速スキャンとマップ", pt: "\"Verificar lentamente em vez disso\": uma verificação lenta e o mapa", zh: "“改为慢速扫描”：慢速扫描并显示地图"));
        probe::destroy(h2);
    }

    // memory: a menu, a dialog, a toast with Undo, thirty times
    let Some(h3) = probe::make(Box::new(scanned(Arc::new(Fake::new(true)), 'C')), &o("winrust_disk_selftest_memory"), composed, (-5000, -5000)) else { return rep.0 };
    probe::show_off_screen(h3);
    probe::pump(400);
    let video = || gfx::gpu_memory().map_or(0.0, |g| g.0);
    let mut seen: Vec<(f64, f64, f64)> = Vec::new();
    for cycle in 1..=30 {
        click_id(h3, ID_TILE + 1, true);
        probe::pump(200);
        key(h3, 0x1B);
        delete_through_menu(h3);
        probe::pump(200);
        key(h3, 0x1B);
        delete_through_menu(h3);
        click_id(h3, ID_DLG_OK, false);
        probe::pump(150);
        click_id(h3, ID_TOAST_UNDO, false);
        probe::pump(60);
        let (ws, pv) = memory_now();
        seen.push((ws, pv, video()));
        if [1, 3, 6, 10, 15, 20, 25, 30].contains(&cycle) {
            println!(
                "{}",
                tf!(
                    "  цикл {}: {} / {} МБ, видео {}",
                    "  cycle {}: {} / {} MB, video {}",
                    ja: "  サイクル {}: {} / {} MB、ビデオ {}",
                    pt: "  ciclo {}: {} / {} MB, vídeo {}",
                    zh: "  循环 {}：{} / {} MB，视频 {}",
                    format!("{cycle:2}"),
                    format!("{ws:.1}"),
                    format!("{pv:.1}"),
                    format!("{:.1}", video())
                )
            );
        }
    }
    let low = |r: &[(f64, f64, f64)]| r.iter().fold((f64::MAX, f64::MAX, f64::MAX), |m, v| (m.0.min(v.0), m.1.min(v.1), m.2.min(v.2)));
    let (first, last) = (low(&seen[2..8]), low(&seen[seen.len() - 6..]));
    rep.check(
        last.1 - first.1 <= 2.0 && last.2 - first.2 <= 4.0,
        &tf!(
            "30 циклов меню, диалога и уведомления с «Отменить»: приватные {} -> {} МБ, видео {} -> {} (рост {} / {})",
            "30 cycles of menu, dialog, toast with Undo: private {} -> {} MB, video {} -> {} (growth {} / {})",
            ja: "メニュー、ダイアログ、元に戻す付きトーストを 30 回: プライベート {} -> {} MB、ビデオ {} -> {} (増加 {} / {})",
            pt: "30 ciclos de menu, diálogo e aviso com Desfazer: privado {} -> {} MB, vídeo {} -> {} (crescimento {} / {})",
            zh: "菜单、对话框及带撤销的提示 30 次循环：专用 {} -> {} MB，视频 {} -> {}（增长 {} / {}）",
            format!("{:.1}", first.1),
            format!("{:.1}", last.1),
            format!("{:.1}", first.2),
            format!("{:.1}", last.2),
            format!("{:+.1}", last.1 - first.1),
            format!("{:+.1}", last.2 - first.2)
        ),
    );
    probe::destroy(h3);
    println!("{}", tf!("{} проверок не пройдено", "{} checks wrong", ja: "{} 件のチェックが失敗", pt: "{} verificações falharam", zh: "{} 项检查未通过", rep.0));
    rep.0
}
