//! topbar: jump lists: the menu of an app button, with its windows, recent files and pin / close / end task
//! (split out of main.rs; shares its items through `super::*`).
use super::*;

/// "1 окно", "3 окна", "5 окон"; "1 window", "2 windows"; "3 个窗口" (no plural in Chinese).
fn windows_ru(n: usize) -> String {
    use i18n::Lang;
    let w = match lang!() {
        Lang::En => if n == 1 { "window" } else { "windows" },
        Lang::Pt => if n == 1 { "janela" } else { "janelas" },
        Lang::Ja => "ウィンドウ",
        Lang::Zh => "个窗口",
        Lang::Ru => match (n % 10, n % 100) {
            (1, x) if x != 11 => "окно",
            (2..=4, x) if !(12..=14).contains(&x) => "окна",
            _ => "окон",
        },
    };
    format!("{n} {w}")
}

/// The full path of the exe behind window `h`, in the case the file system reports (`exe_of` lower-cases it).
unsafe fn exe_path(h: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let p = OpenProcess(0x1000, 0, pid); // PROCESS_QUERY_LIMITED_INFORMATION
    if p.is_null() {
        return String::new();
    }
    let (mut b, mut n) = ([0u16; 520], 520u32);
    let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n);
    CloseHandle(p);
    if ok == 0 { String::new() } else { String::from_utf16_lossy(&b[..n as usize]) }
}

/// Right click on an app button: its jump list (`ui::jump`). The app on top, its windows, its recent files when Windows keeps
/// a list for it, then open / pin / move / Start, and below close and end process in red.
pub(crate) unsafe fn jump_list(h: i32) {
    use ui::jump::{Act, Data, JumpPanel, Pick, Recent, Win};
    #[derive(Clone, Copy)]
    enum A {
        Open,
        CopyPath,
        Pin,
        Left,
        Right,
        Start,
        Desk(usize),
    }
    if ui::panel::is_open(ui::panel::Id::Jump) && JL_KEY.get() == Some(h) && bars::cur().is_some_and(|b| bars::lit(&b)) {
        return ui::panel::close(); // the same button again
    }
    let Some(anchor) = anchor(h) else { return };
    let (pin, wins, bicon) = btn_at(h).unwrap_or((None, vec![], null_mut()));
    let exe = wins.first().map(|&w| exe_of(w)).unwrap_or_default();
    // the app the first window stands for: Steam for a window of steamwebhelper.exe
    let app = wins.first().map(|&w| appid::of(w, &win_meta(w).0));
    let (lnk, picon, manager) = pin.and_then(|p| PINS.with_borrow(|p2| p2.get(p).map(|x| (wstr_of(&x.lnk), x.icon, x.file_manager)))).unwrap_or_default();
    let launch = match (&app, lnk.is_empty()) {
        (_, false) => lnk.clone(),
        (Some(a), true) => a.open_target(),
        (None, true) => exe.clone(),
    };
    let stem = std::path::Path::new(&lnk).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let name: String = match (&app, lnk.is_empty()) {
        _ if manager => file_manager::name().into(), // Explorer's pin and the file manager's are one button, named for what opens
        (Some(a), true) => a.name.clone(),
        (None, true) => appid::stem_title(&exe),
        _ => stem.chars().take(1).flat_map(char::to_uppercase).chain(stem.chars().skip(1)).collect(),
    };
    let meta = match (wins.len(), pin.is_some()) {
        (0, _) => t!("Закреплено · не запущено", "Pinned · not running", ja: "固定済み · 未起動", pt: "Fixado · não está em execução", zh: "已固定 · 未运行").to_string(),
        (n, true) => tf!("Закреплено · {}", "Pinned · {}", ja: "固定済み · {}", pt: "Fixado · {}", zh: "已固定 · {}", windows_ru(n)),
        (n, false) => tf!("Запущено · {}", "Running · {}", ja: "実行中 · {}", pt: "Em execução · {}", zh: "运行中 · {}", windows_ru(n)),
    };
    let icon = if picon.is_null() { bicon } else { picon };
    let fg = GetForegroundWindow();
    let rows: Vec<Win> = wins.iter().take(6).map(|&w| Win { hwnd: w as isize, title: window_title(w), active: w == fg }).collect();

    let mut acts: Vec<Act> = Vec::new();
    let mut what: Vec<A> = Vec::new();
    let mut add = |a: A, icon: &'static str, label: &str| {
        acts.push(Act { icon, label: label.to_string() });
        what.push(a);
    };
    if !launch.is_empty() {
        add(A::Open, "M4 5h16v14H4zM12 9v6M9 12h6", if wins.is_empty() { t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开") } else { t!("Новое окно", "New window", ja: "新しいウィンドウ", pt: "Nova janela", zh: "新建窗口") });
    }
    // the path as the file system spells it: the pin's target, else the running exe (#589)
    let copy = if lnk.is_empty() { wins.first().map(|&w| exe_path(w)).unwrap_or_default() } else { lnk_path(&wide(&lnk)) };
    if !copy.is_empty() {
        add(A::CopyPath, "M8 8h11v12H8zM5 16V4h11", t!("Копировать путь", "Copy path", ja: "パスをコピー", pt: "Copiar caminho", zh: "复制路径"));
    }
    if pin.is_some() {
        add(A::Pin, G_UNPIN_BAR, pin_bar_label(true));
    } else if !exe.is_empty() {
        add(A::Pin, G_PIN_BAR, pin_bar_label(false));
    }
    if let Some(p) = pin.filter(|_| !lnk.is_empty()) {
        let n = PINS.with_borrow(|p| p.len());
        if p > 0 {
            add(A::Left, if vert() { "M6 15l6-6 6 6" } else { "M15 6l-6 6 6 6" }, if vert() { t!("Выше", "Move up", ja: "上へ移動", pt: "Mover para cima", zh: "上移") } else { t!("Сдвинуть влево", "Move left", ja: "左へ移動", pt: "Mover para a esquerda", zh: "左移") });
        }
        if p + 1 < n {
            add(A::Right, if vert() { "M6 9l6 6 6-6" } else { "M9 6l6 6-6 6" }, if vert() { t!("Ниже", "Move down", ja: "下へ移動", pt: "Mover para baixo", zh: "下移") } else { t!("Сдвинуть вправо", "Move right", ja: "右へ移動", pt: "Mover para a direita", zh: "右移") });
        }
    }
    if !launch.is_empty() {
        let s = apps::start_pinned(&launch);
        add(
            A::Start,
            if s { "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM14 16.5h6" } else { "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM17 14v6M14 17h6" },
            if s { t!("Убрать из Пуска", "Remove from Start", ja: "スタートから削除", pt: "Remover do Iniciar", zh: "从开始菜单移除") } else { t!("Добавить в Пуск", "Add to Start", ja: "スタートに追加", pt: "Adicionar ao Iniciar", zh: "添加到开始菜单") },
        );
    }

    // the bar's own desktops: the app's windows on this one can go to another (the first three others, for a short menu)
    if vdesk::can_move() && !wins.is_empty() {
        let (desks, cur) = vdesk::desktops();
        for (i, d) in desks.iter().enumerate().filter(|&(i, _)| i != cur).take(3) {
            add(A::Desk(i), "M3 5h18v11H3zM8 20h8M12 16v4M8.5 10.5h6M12 8l2.5 2.5L12 13", &tf!("Переместить на «{}»", "Move to {}", ja: "{} に移動", pt: "Mover para {}", zh: "移动到{}", d.name));
        }
    }

    // the app's own recent files, if Windows keeps a list for it: by its AppUserModelID (the window's, else the shortcut's),
    // else by the exe path. An app without a list shows no block.
    let aumid = wins.first().map(|&w| win_aumid(w)).filter(|a| !a.is_empty()).or_else(|| (!lnk.is_empty()).then(|| lnk_aumid(&wide(&lnk))).filter(|a| !a.is_empty()));
    let docs = aumid.map(|id| recent::recent(&id, 5)).filter(|d| !d.is_empty()).or_else(|| (!exe.is_empty()).then(|| recent::recent(&exe, 5))).unwrap_or_default();
    let recent_rows: Vec<Recent> = docs.iter().map(|d| Recent { name: d.name.clone(), folder: d.folder }).collect();
    let paths: Vec<String> = docs.into_iter().map(|d| d.path).collect();

    let running = !wins.is_empty();
    let data = Data {
        icon: wicon(icon),
        name,
        meta,
        running,
        wins: rows,
        recent: recent_rows,
        acts,
        close: running.then(|| if wins.len() > 1 { t!("Закрыть все окна", "Close all windows", ja: "すべてのウィンドウを閉じる", pt: "Fechar todas as janelas", zh: "关闭所有窗口") } else { t!("Закрыть окно", "Close window", ja: "ウィンドウを閉じる", pt: "Fechar janela", zh: "关闭窗口") }.to_string()),
        kill: (running && i18n::style::SHOW_KILL.get()).then(|| t!("Завершить процесс", "End process", ja: "プロセスを終了", pt: "Finalizar processo", zh: "结束进程").to_string()),
        // the mark's own colour, kept per app (its `appid` group, not its exe: one exe may host many apps)
        mark: (running && i18n::style::mark() != i18n::style::Mark::None).then(|| ui::jump::MarkColor { chosen: badges::color(&wins), icon: icon_color(icon) }),
    };
    let mark_key = wins.first().map(|&w| badges::key_of(w)).unwrap_or_default();
    let app = app.map(|a| (*a).clone());
    let first_pid = wins.first().map_or(0, |&w| { let mut pid = 0; GetWindowThreadProcessId(w, &mut pid); pid });
    let pick = move |p: Pick| unsafe {
        match p {
            Pick::Window(w) => {
                bring(w as HWND);
            }
            Pick::CloseWindow(w) => close_window(w as HWND),
            Pick::Recent(i) => paths.get(i).iter().for_each(|p| open(&wide(p))),
            Pick::Act(i) => match what.get(i).copied() {
                // an app found by its window (no pin) starts the way it was resolved: a Java app with its jar, as the user
                Some(A::Open) => match &app {
                    Some(a) if lnk.is_empty() => a.start(),
                    _ => open(&wide(&launch)),
                },
                Some(A::CopyPath) => {
                    // another app may hold the clipboard for a moment
                    for _ in 0..5 {
                        if hist::set_text(BAR.load(Relaxed) as HWND, &copy) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                }
                Some(A::Pin) => {
                    // by path, not by the index seen when the menu opened: PINS may have changed meanwhile
                    match PINS.with_borrow(|p| p.iter().position(|x| !lnk.is_empty() && wstr_of(&x.lnk) == lnk)) {
                        Some(p) => unpin(p),
                        // the app the window stands for, not the exe of its helper process
                        None if lnk.is_empty() => match wins.first().map(|&w| (*appid::fresh(w)).clone()).filter(|a| !a.exe.is_empty()).or_else(|| app.clone()) {
                            Some(a) => pin_app(&a),
                            None => pin_exe(&exe, &proc_args(first_pid)),
                        },
                        None => {}
                    }
                    refresh_buttons(); // the buttons hold indices into PINS: a stale one would index past the end on the next paint
                }
                Some(a @ (A::Left | A::Right)) => {
                    // by path again; the new order is saved and load_pins takes it
                    if let Some(p) = PINS.with_borrow(|p| p.iter().position(|x| wstr_of(&x.lnk) == lnk)) {
                        let to = if matches!(a, A::Left) { p.wrapping_sub(1) } else { p + 1 };
                        if PINS.with_borrow_mut(|v| (to < v.len()).then(|| v.swap(p, to))).is_some() {
                            save_pin_order();
                            refresh_buttons();
                        }
                    }
                }
                Some(A::Start) => apps::start_toggle(&launch),
                Some(A::Desk(i)) => wins.iter().for_each(|&w| {
                    vdesk::move_window(w, i);
                }),
                None => {}
            },
            Pick::Mark(c) => {
                if !mark_key.is_empty() {
                    badges::set_color(&mark_key, c);
                }
            }
            Pick::CloseAll => wins.iter().for_each(|&w| close_window(w)),
            Pick::Kill => {
                let mut pids: Vec<u32> = wins
                    .iter()
                    .map(|&w| {
                        let mut pid = 0u32;
                        GetWindowThreadProcessId(w, &mut pid);
                        pid
                    })
                    .collect();
                pids.sort_unstable();
                pids.dedup(); // several windows of one app: one kill (and at most one UAC prompt), not one per window
                for pid in pids {
                    let p = OpenProcess(1, 0, pid); // PROCESS_TERMINATE; works on elevated apps when the bar itself runs elevated
                    if p.is_null() || TerminateProcess(p, 1) == 0 {
                        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide("taskkill.exe").as_ptr(), wide(&format!("/F /T /PID {pid}")).as_ptr(), null(), SW_HIDE);
                    }
                    if !p.is_null() {
                        CloseHandle(p);
                    }
                }
            }
        }
        bars::invalidate_all();
    };
    JL_KEY.set(Some(h));
    ui::panel::open(Box::new(JumpPanel::new(data, anchor.side, pick)), anchor);
}
