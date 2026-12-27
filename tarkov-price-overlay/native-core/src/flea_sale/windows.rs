use std::io;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::thread::sleep;
use std::time::{Duration, Instant};

use dact_native::{capture, ocr};
use image::RgbImage;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEINPUT, VK_CONTROL, VK_ESCAPE, VK_F8, VK_LBUTTON, VK_LWIN, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetClipCursor, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
    SetCursorPos, WindowFromPoint, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_HOTKEY,
};

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Bounds {
    fn client_point(self, (x, y): (i32, i32)) -> Option<(u32, u32)> {
        let x = u32::try_from(x.checked_sub(self.x)?).ok()?;
        let y = u32::try_from(y.checked_sub(self.y)?).ok()?;
        (x < self.width && y < self.height).then_some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::{absolute_coordinate, Bounds};

    #[test]
    fn maps_cursor_positions_on_either_side_of_a_secondary_monitor() {
        let bounds = Bounds { x: -1920, y: 40, width: 1920, height: 1080 };
        assert_eq!(bounds.client_point((-1810, 400)), Some((110, 360)));
        assert_eq!(bounds.client_point((-200, 400)), Some((1720, 360)));
        assert_eq!(bounds.client_point((-1921, 400)), None);
        assert_eq!(bounds.client_point((0, 400)), None);
        assert_eq!(bounds.client_point((-500, 39)), None);
    }

    #[test]
    fn absolute_mouse_coordinate_targets_the_center_of_the_pixel() {
        let desktop_left = -1920;
        let desktop_width = 4480;
        for x in [-1920, -1900, -1, 0, 1280, 2559] {
            let scaled = absolute_coordinate(x, desktop_left, desktop_width).unwrap();
            assert!((0..=65535).contains(&scaled));
            assert_eq!(desktop_left + scaled * desktop_width / 65536, x);
        }
        assert_eq!(absolute_coordinate(-1921, desktop_left, desktop_width), None);
        assert_eq!(absolute_coordinate(2560, desktop_left, desktop_width), None);
        assert_eq!(absolute_coordinate(0, 0, 0), None);
    }
}

fn client_bounds(hwnd: HWND) -> Option<Bounds> {
    let mut point: POINT = unsafe { zeroed() };
    let mut rect: RECT = unsafe { zeroed() };
    if unsafe { GetClientRect(hwnd, &mut rect) == 0 || ClientToScreen(hwnd, &mut point) == 0 } {
        return None;
    }
    Some(Bounds {
        x: point.x, y: point.y, width: rect.right.try_into().ok()?, height: rect.bottom.try_into().ok()?,
    })
}

fn process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn is_tarkov(pid: u32) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    let mut path = [0u16; 520];
    let mut length = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) };
    unsafe { CloseHandle(handle) };
    ok != 0 && String::from_utf16_lossy(&path[..length as usize]).rsplit('\\').next()
        .is_some_and(|name| name.eq_ignore_ascii_case("EscapeFromTarkov.exe"))
}

fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

struct Game {
    hwnd: HWND,
    pid: u32,
    bounds: Bounds,
}

impl Game {
    fn active() -> Result<Self, String> {
        let hwnd = unsafe { GetForegroundWindow() };
        let pid = process(hwnd);
        if pid == 0 || !is_tarkov(pid) {
            return Err("Переключитесь на окно Tarkov и нажмите сочетание ещё раз.".into());
        }
        let bounds = client_bounds(hwnd).ok_or("Не удалось определить положение окна игры.")?;
        if !supported_dimensions(bounds.width, bounds.height) {
            return Err("Поддерживается окно Tarkov 16:9 от 1280×720.".into());
        }
        Ok(Self { hwnd, pid, bounds })
    }

    fn check(&self) -> Result<(), String> {
        if down(VK_ESCAPE) || unsafe { GetForegroundWindow() } != self.hwnd || client_bounds(self.hwnd) != Some(self.bounds) {
            return Err("Операция отменена: окно игры изменилось или нажата Esc.".into());
        }
        Ok(())
    }

    fn capture_crop(&self, (x, y, w, h): context::Crop) -> Result<RgbImage, String> {
        self.check()?;
        let mut pixels = vec![0; w as usize * h as usize * 4];
        capture::screen(&mut pixels, self.bounds.x + x as i32, self.bounds.y + y as i32, w, h)
            .map_err(|error| error.to_string())?;
        Ok(ocr::rgb_from_screen(&pixels, w, h, 4))
    }

    fn full_frame(&self) -> Result<RgbImage, String> {
        self.capture_crop((0, 0, self.bounds.width, self.bounds.height))
    }

    fn screen_point(&self, (x, y): (u32, u32)) -> POINT {
        POINT { x: self.bounds.x + x as i32, y: self.bounds.y + y as i32 }
    }

    fn click(&self, point: POINT) -> Result<(), String> {
        self.click_button(point, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    }

    fn click_button(&self, point: POINT, press: u32, release: u32) -> Result<(), String> {
        if [VK_LBUTTON, VK_RBUTTON, VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down) {
            return Err("Отпустите кнопки мыши и клавиши-модификаторы.".into());
        }
        self.move_to(point)?;
        self.send_mouse_at(point, mouse_input(0, 0, press))?;
        sleep(Duration::from_millis(28));
        let release = mouse_input(0, 0, release);
        self.send_mouse_at(point, release).inspect_err(|_| {
            let _ = send(&[release]);
        })
    }

    fn move_to(&self, point: POINT) -> Result<(), String> {
        self.check()?;
        if unsafe { process(WindowFromPoint(point)) } != self.pid {
            return Err("Элемент игры перекрыт другим окном.".into());
        }
        if capture::cursor().is_some_and(|(x, y)| x.abs_diff(point.x) <= 1 && y.abs_diff(point.y) <= 1) {
            return Ok(());
        }
        send(&[absolute_mouse_move(point)?])?;
        sleep(Duration::from_millis(22));
        self.check()?;
        if !capture::cursor().is_some_and(|(x, y)| x.abs_diff(point.x) <= 1 && y.abs_diff(point.y) <= 1) {
            return Err("Курсор переместился до нажатия.".into());
        }
        Ok(())
    }

    fn send_mouse_at(&self, point: POINT, button: INPUT) -> Result<(), String> {
        self.check()?;
        if unsafe { process(WindowFromPoint(point)) } != self.pid {
            return Err("Элемент игры перекрыт другим окном.".into());
        }
        let movement = absolute_mouse_move(point)?;
        send(&[movement, button])
    }

    fn click_at(&self, area: Area) -> Result<(), String> {
        let point = dialog::center(area.at(self.bounds.width, self.bounds.height));
        self.click(self.screen_point(point))
    }

    fn drag_scrollbar(&self, from: (u32,u32), to: (u32,u32)) -> Result<(), String> {
        self.send_mouse_at(self.screen_point(from), mouse_input(0, 0, MOUSEEVENTF_LEFTDOWN))?;
        sleep(Duration::from_millis(60));
        let release = mouse_input(0, 0, MOUSEEVENTF_LEFTUP);
        let result = (|| {
            self.check()?;
            send(&[absolute_mouse_move(self.screen_point(to))?])?;
            sleep(Duration::from_millis(120));
            self.send_mouse_at(self.screen_point(to), release)
        })();
        if result.is_err() {
            let _ = send(&[release]);
        }
        result
    }

    fn enter_price(&self, amount: u32, paced: bool) -> Result<(), String> {
        let key = |vk, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..unsafe { zeroed() } } },
        };
        self.check()?;
        if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down) {
            return Err("Отпустите модификаторы клавиатуры.".into());
        }
        send(&[key(VK_CONTROL, 0), key(u16::from(b'A'), 0),
            key(u16::from(b'A'), KEYEVENTF_KEYUP), key(VK_CONTROL, KEYEVENTF_KEYUP)])?;
        if !paced {
            let keys: Vec<_> = amount.to_string().bytes().flat_map(|digit| {
                [key(u16::from(digit), 0), key(u16::from(digit), KEYEVENTF_KEYUP)]
            }).collect();
            sleep(Duration::from_millis(22));
            self.check()?;
            return send(&keys);
        }
        for digit in amount.to_string().bytes() {
            sleep(Duration::from_millis(22));
            self.check()?;
            let vk = u16::from(digit);
            send(&[key(vk, 0), key(vk, KEYEVENTF_KEYUP)])?;
        }
        Ok(())
    }
}

fn absolute_coordinate(value: i32, start: i32, size: i32) -> Option<i32> {
    let offset = value.checked_sub(start)?;
    if !(0..size).contains(&offset) {
        return None;
    }
    Some(((2 * i64::from(offset) + 1) * 65536 / (2 * i64::from(size))) as i32)
}

fn absolute_mouse_move(point: POINT) -> Result<INPUT, String> {
    let mut clip: RECT = unsafe { zeroed() };
    if unsafe { GetClipCursor(&mut clip) } == 0
        || !(clip.left..clip.right).contains(&point.x) || !(clip.top..clip.bottom).contains(&point.y) {
        return Err("Цель щелчка за пределами доступной области курсора.".into());
    }
    let (x, y) = unsafe {
        (
            absolute_coordinate(point.x, GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN)),
            absolute_coordinate(point.y, GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)),
        )
    };
    let (x, y) = x.zip(y).ok_or("Цель щелчка за пределами рабочего стола.")?;
    Ok(mouse_input(x, y, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK))
}

fn mouse_input(dx: i32, dy: i32, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, dwFlags: flags, ..unsafe { zeroed() } } },
    }
}

fn send(events: &[INPUT]) -> Result<(), String> {
    if unsafe { SendInput(events.len() as u32, events.as_ptr(), size_of::<INPUT>() as i32) } == events.len() as u32 {
        Ok(())
    } else {
        Err("Windows не передала ввод в игру.".into())
    }
}

fn open_from_cursor(game: &Game, ocr: &mut OcrEngine, origin: (i32, i32), action: context::MenuAction) -> Result<(), String> {
    let point = game.bounds.client_point(origin).ok_or("Наведите курсор на предмет в окне Tarkov.")?;
    let [bounds, wide] = context::menu_regions((game.bounds.width, game.bounds.height), point);
    let original = game.capture_crop(wide)?;
    let before = context::crop(&original, (bounds.0 - wide.0, bounds.1 - wide.1, bounds.2, bounds.3));
    game.click_button(POINT { x: origin.0, y: origin.1 }, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)?;
    let started = Instant::now();
    sleep(Duration::from_millis(25));
    loop {
        let mut try_region = |region_bounds, region_before: &RgbImage| -> Result<Option<()>, String> {
            let opened = game.capture_crop(region_bounds)?;
            if let Some(command) = context::read_menu(ocr, region_before, &opened, region_bounds, action)? {
                game.move_to(game.screen_point(command))?;
                let current = game.capture_crop(region_bounds)?;
                if context::verify_menu_row(ocr, region_before, &current, region_bounds, command, action)? {
                    game.click(game.screen_point(command))?;
                    append_log(&format!("context action={action:?} at {command:?}"));
                    if action == context::MenuAction::SearchItem {
                        for attempt in 1..=2 {
                            sleep(Duration::from_millis(220));
                            let after = game.capture_crop(region_bounds)?;
                            if !context::verify_menu_row(ocr, region_before, &after, region_bounds, command, action)? {
                                return Ok(Some(()));
                            }
                            if attempt == 2 {
                                return Err("Меню осталось открытым после нажатия «Поиск по предмету». Лот не размещён.".into());
                            }
                            let screen = game.screen_point(command);
                            if capture::cursor() != Some((screen.x, screen.y)) {
                                return Err("Курсор переместился с пункта «Поиск по предмету».".into());
                            }
                            append_log("search menu still open, retrying click");
                            game.click(screen)?;
                        }
                    }
                    return Ok(Some(()));
                }
            }
            Ok(None)
        };
        if try_region(bounds, &before)?.is_some() {
            return Ok(());
        }
        if started.elapsed() >= Duration::from_millis(120) && try_region(wide, &original)?.is_some() {
            return Ok(());
        }
        if started.elapsed() >= Duration::from_secs(3) {
            return Err(action.missing().into());
        }
        sleep(Duration::from_millis(35));
    }
}

fn offer_frame(game: &Game, ocr: &mut OcrEngine) -> Result<(RgbImage, SelectedItem), String> {
    let started = Instant::now();
    let mut error = dialog::NOT_FOUND.to_owned();
    loop {
        if dialog::is_open(&game.capture_crop(CLOSE.at(game.bounds.width, game.bounds.height))?) {
            let frame = game.full_frame()?;
            if dialog::is_open(&CLOSE.crop(&frame)) {
                match read_selected_item(ocr, &frame) {
                    Ok(item) => return Ok((frame, item)),
                    Err(reason) => error = reason,
                }
            }
        }
        if started.elapsed() >= Duration::from_secs(3) {
            return Err(error);
        }
        sleep(Duration::from_millis(20));
    }
}

fn cursor_item(game: &Game, ocr: &mut OcrEngine, frame: &RgbImage, origin: (i32, i32)) -> Result<String, String> {
    let point = game.bounds.client_point(origin).ok_or("Наведите курсор на предмет в окне Tarkov.")?;
    context::hovered_item(ocr, frame, point)
}

fn read_hovered_name(game: &Game, ocr: &mut OcrEngine, origin: (i32, i32)) -> Result<Option<String>, String> {
    game.check()?;
    if capture::cursor() != Some(origin) {
        return Err("Курсор переместился с выбранного предмета.".into());
    }
    let Some(point) = game.bounds.client_point(origin) else {
        return Err("Наведите курсор на предмет в окне Tarkov.".into());
    };
    let bounds = context::hover_bounds((game.bounds.width, game.bounds.height), point);
    let started = Instant::now();
    loop {
        if capture::cursor() != Some(origin) {
            return Err("Курсор переместился с выбранного предмета.".into());
        }
        let crop_img = game.capture_crop(bounds)?;
        if let Ok(name) = context::hovered_item_in_crop(ocr, &crop_img, bounds, point, game.bounds.height) {
            return Ok(Some(name));
        }
        if started.elapsed() >= Duration::from_millis(180) {
            return Ok(None);
        }
        sleep(Duration::from_millis(45));
    }
}

fn close_offer(game: &Game) -> Result<(), String> {
    let close = CLOSE.at(game.bounds.width, game.bounds.height);
    if !dialog::is_open(&game.capture_crop(close)?) {
        return Ok(());
    }
    game.click_at(CLOSE)?;
    let started = Instant::now();
    loop {
        sleep(Duration::from_millis(35));
        if !dialog::is_open(&game.capture_crop(close)?) {
            return Ok(());
        }
        if started.elapsed() >= Duration::from_secs(3) {
            return Err("Не удалось закрыть окно «Выставление лотов».".into());
        }
    }
}

fn return_to_tab(game: &Game, ocr: &mut OcrEngine, tab: market::SourceTab) -> Result<(), String> {
    let strip_area = market::TAB_STRIP.at(game.bounds.width, game.bounds.height);
    let strip = game.capture_crop(strip_area)?;
    if market::active_tab_in_strip(&strip, game.bounds.width, game.bounds.height) == Some(tab) {
        return Ok(());
    }
    let frame = game.full_frame()?;
    if !tab.visible(ocr, &frame)? {
        return Err("Не удалось распознать вкладку исходного предмета.".into());
    }
    game.click_at(tab.area())?;
    let started = Instant::now();
    loop {
        sleep(Duration::from_millis(35));
        let strip = game.capture_crop(strip_area)?;
        if market::active_tab_in_strip(&strip, game.bounds.width, game.bounds.height) == Some(tab) {
            sleep(Duration::from_millis(100));
            return Ok(());
        }
        if started.elapsed() >= Duration::from_secs(5) {
            return Err("Не удалось вернуться на вкладку исходного предмета.".into());
        }
    }
}

fn search_selected_from_modal(game: &Game, ocr: &mut OcrEngine, item: &SelectedItem, point: (u32, u32)) -> Result<(), String> {
    let screen = game.screen_point(point);
    let action = context::MenuAction::SearchItem;
    match open_from_cursor(game, ocr, (screen.x, screen.y), action) {
        Ok(()) => {
            sleep(Duration::from_millis(500));
            close_offer(game)?;
            return Ok(());
        }
        Err(error) if error == action.missing() => {}
        Err(error) => return Err(error),
    }
    close_offer(game)?;
    return_to_tab(game, ocr, market::SourceTab::Character)?;
    let frame = game.full_frame()?;
    let point = market::character_stash_point(&frame, point).ok_or("Не удалось найти выбранный предмет в схроне.")?;
    let screen = game.screen_point(point);
    game.move_to(screen)?;
    let origin = (screen.x, screen.y);
    if !read_hovered_name(game, ocr, origin)?.is_some_and(|name| market::same_name(&name, &item.name)) {
        return Err("Выбранный предмет не подтверждён в схроне. Наведите курсор на него во вкладке «Персонаж».".into());
    }
    open_from_cursor(game, ocr, origin, action)
}

struct MarketSnapshot {
    offer: market::TableOffer,
    frame: RgbImage,
}

fn wait_market_snapshot(game: &Game, ocr: &mut OcrEngine, expected: Option<&str>) -> Result<MarketSnapshot, String> {
    let started = Instant::now();
    let strip_area = market::TAB_STRIP.at(game.bounds.width, game.bounds.height);
    let mut pointer_cleared = false;
    let mut sort_clicks = 0u8;
    let mut previous: Option<MarketSnapshot> = None;
    if expected.is_none() {
        sleep(Duration::from_millis(140));
    }
    loop {
        let strip = game.capture_crop(strip_area)?;
        if market::active_tab_in_strip(&strip, game.bounds.width, game.bounds.height) != Some(market::SourceTab::Flea) {
            previous = None;
            if started.elapsed() >= Duration::from_secs(15) {
                let frame = game.full_frame()?;
                append_log(&format!("market timeout expected={expected:?} tab={:?}", market::active_tab(&frame)));
                return Err("После нажатия «Поиск по предмету» игра не открыла барахолку. Лот не размещён.".into());
            }
            sleep(Duration::from_millis(80));
            continue;
        }
        if !pointer_cleared {
            game.move_to(game.screen_point((game.bounds.width / 2, game.bounds.height / 18)))?;
            pointer_cleared = true;
            sleep(Duration::from_millis(40));
            append_log("flea tab active after item search");
        }
        let frame = game.full_frame()?;
        let sort = market::sort_direction(&frame);
        if let Some(snapshot) = previous.take() {
            if sort == market::Sort::Ascending && snapshot.offer.unchanged(&snapshot.frame, &frame) {
                append_log(&format!("market snapshot='{}' after {}ms", snapshot.offer.name, started.elapsed().as_millis()));
                return Ok(MarketSnapshot { offer: snapshot.offer, frame });
            }
            previous = Some(snapshot);
        }
        let observed = market::table_offer(ocr, &frame, expected)?;
        let observed_name = observed.as_ref().map(|offer| offer.name.clone());
        if let Some(offer) = observed.filter(|offer| expected.is_none_or(|item| market::same_name(&offer.name, item))) {
            match sort {
                market::Sort::Descending if sort_clicks == 0 => {
                    game.click_at(market::SORT)?;
                    sort_clicks += 1;
                    previous = None;
                    append_log("sort ascending");
                    sleep(Duration::from_millis(350));
                    continue;
                }
                market::Sort::Unknown if sort_clicks < 2 => {
                    game.click_at(market::SORT)?;
                    sort_clicks += 1;
                    previous = None;
                    append_log("sort from unknown");
                    sleep(Duration::from_millis(350));
                    continue;
                }
                market::Sort::Ascending => {
                    if previous.as_ref().is_some_and(|snapshot| market::same_name(&snapshot.offer.name, &offer.name)) {
                        append_log(&format!("market snapshot='{}' after {}ms", offer.name, started.elapsed().as_millis()));
                        return Ok(MarketSnapshot { offer, frame });
                    }
                    previous = Some(MarketSnapshot { offer, frame });
                    sleep(Duration::from_millis(90));
                    continue;
                }
                _ => previous = None,
            }
        } else {
            previous = None;
        }
        if started.elapsed() >= Duration::from_secs(15) {
            append_log(&format!("market timeout expected={expected:?} row={observed_name:?} sort={sort:?}"));
            let reason = match observed_name {
                None if matches!(market::active_tab(&frame), Some(market::SourceTab::Character | market::SourceTab::Traders)) => {
                    "После нажатия «Поиск по предмету» игра не открыла барахолку."
                }
                None => "Не удалось распознать первую строку предложений.",
                Some(name) if expected.is_some_and(|item| !market::same_name(&name, item)) => {
                    "Название в предложениях не совпало с выбранным предметом."
                }
                _ if sort != market::Sort::Ascending => "Не удалось подтвердить сортировку по возрастанию цены.",
                _ => "Не удалось подтвердить цену в рублях в первых предложениях.",
            };
            return Err(format!("{reason} Лот не размещён."));
        }
        sleep(Duration::from_millis(120));
    }
}

fn restore_selection(game: &Game, ocr: &mut OcrEngine, original: &RgbImage, item: &SelectedItem,
                     points: &[(u32, u32)]) -> Result<RgbImage, String> {
    game.click_at(market::ADD)?;
    let started = Instant::now();
    let mut frame = loop {
        sleep(Duration::from_millis(120));
        let frame = game.full_frame()?;
        if dialog::is_open(&CLOSE.crop(&frame)) {
            break frame;
        }
        if started.elapsed() > Duration::from_secs(3) {
            return Err(dialog::NOT_FOUND.into());
        }
    };
    if let Ok(selected) = read_selected_item(ocr, &frame) {
        if item.verify(&selected).is_ok() {
            return Ok(frame);
        }
        return Err("После открытия окна выбран другой предмет. Лот не размещён.".into());
    }
    if let (Some(from), Some(to)) = (market::scrollbar_center(&frame), market::scrollbar_center(original)) {
        if from.1.abs_diff(to.1) > 5 {
            game.drag_scrollbar(from, to)?;
            sleep(Duration::from_millis(150));
            frame = game.full_frame()?;
            if market::scrollbar_center(&frame).is_none_or(|p| p.1.abs_diff(to.1) > 8) {
                return Err("Не удалось восстановить положение схрона.".into());
            }
        }
    }

    for &point in points {
        if market::selected_points(&frame).iter().any(|p| p.0.abs_diff(point.0) <= 12 && p.1.abs_diff(point.1) <= 12) {
            continue;
        }
        game.click(game.screen_point(point))?;
        let (current, selected) = offer_frame(game, ocr)?;
        if !market::same_name(&item.name, &selected.name) || selected.quantity > item.quantity {
            return Err("Выделение в схроне изменилось. Лот не размещён.".into());
        }
        if item.verify(&selected).is_ok() {
            return Ok(current);
        }
        frame = current;
    }
    Err("Не удалось восстановить выбранное количество. Лот не размещён.".into())
}

fn sell(game: &Game, engine: &mut Option<OcrEngine>, quote: bool, origin: (i32, i32), gap_percent: u8) -> Result<(), String> {
    let started = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_F8].into_iter().any(down) {
        game.check()?;
        if started.elapsed() > Duration::from_secs(2) {
            return Err("Отпустите клавиши сочетания.".into());
        }
        sleep(Duration::from_millis(20));
    }
    if engine.is_none() {
        *engine = Some(OcrEngine::open(&assets()?)?);
    }
    let ocr = engine.as_mut().ok_or("Не удалось запустить распознавание цены.")?;
    let (original, item, snapshot, restore_points) = if dialog::is_open(&game.capture_crop(CLOSE.at(game.bounds.width, game.bounds.height))?) {
        let (original, item) = offer_frame(game, ocr)?;
        let points = market::selected_points(&original);
        if points.len() > item.quantity as usize {
            return Err("Не удалось однозначно определить выбранные ячейки схрона. Лот не размещён.".into());
        }
        let point = points.first().copied().ok_or("Выбранный предмет в окне лота не виден.")?;
        read_requirements(ocr, &original)?;
        search_selected_from_modal(game, ocr, &item, point)?;
        let snapshot = wait_market_snapshot(game, ocr, Some(&item.name))?;
        (original, item, snapshot, Some(points))
    } else {
        let hovered = read_hovered_name(game, ocr, origin)?;
        let bounds = market::TAB_STRIP.at(game.bounds.width, game.bounds.height);
        let tab = market::active_tab_in_strip(&game.capture_crop(bounds)?, game.bounds.width, game.bounds.height)
            .unwrap_or(market::SourceTab::Character);
        append_log(&format!("hovered={hovered:?} source={tab:?}"));
        open_from_cursor(game, ocr, origin, context::MenuAction::SearchItem)?;
        let snapshot = wait_market_snapshot(game, ocr, hovered.as_deref())?;
        return_to_tab(game, ocr, tab)?;
        open_from_cursor(game, ocr, origin, context::MenuAction::CreateLot)?;
        let (mut original, mut item) = offer_frame(game, ocr)?;
        if !market::same_name(&snapshot.offer.name, &item.name) {
            if let Ok(alt) = item_field_scaled(ocr, &original, ITEM_LAST_LINE, 2.5) {
                if market::same_name(&snapshot.offer.name, &alt) {
                    item.name = alt;
                }
            }
        }
        if !market::same_name(&snapshot.offer.name, &item.name) {
            sleep(Duration::from_millis(120));
            if let Ok((retry_frame, mut retry_item)) = offer_frame(game, ocr) {
                if !market::same_name(&snapshot.offer.name, &retry_item.name) {
                    if let Ok(alt) = item_field_scaled(ocr, &retry_frame, ITEM_LAST_LINE, 2.5) {
                        if market::same_name(&snapshot.offer.name, &alt) {
                            retry_item.name = alt;
                        }
                    }
                }
                if market::same_name(&snapshot.offer.name, &retry_item.name) {
                    original = retry_frame;
                    item = retry_item;
                }
            }
        }
        (original, item, snapshot, None)
    };
    append_log(&format!("item='{}' qty={}", item.name, item.quantity));
    let market_offer = if market::same_name(&snapshot.offer.name, &item.name) {
        snapshot.offer
    } else {
        let reread = market::table_offer(ocr, &snapshot.frame, Some(&item.name))?;
        let Some(offer) = reread.filter(|offer| market::same_name(&offer.name, &item.name)) else {
            append_log(&format!("name mismatch: snapshot='{}' item='{}'", snapshot.offer.name, item.name));
            return Err("Предложения относятся к другому предмету. Лот не размещён.".into());
        };
        offer
    };
    let prices = market_offer.prices(ocr, &snapshot.frame, &item.name)?
        .ok_or("Не удалось прочитать действующие предложения в рублях за штуку. Лот не размещён.")?;
    let frame = if let Some(points) = restore_points {
        restore_selection(game, ocr, &original, &item, &points)?
    } else {
        original
    };
    let offer = Offer { item, prices };
    let amount = offer.prices.listing_price(gap_percent)?;
    append_log(&format!("market prices={:?} gap={gap_percent}% listing={amount}", offer.prices));
    read_requirements(ocr, &frame)?;
    let price_bounds = PRICE_TEXT.at(frame.width(), frame.height());
    let submit_bounds = SUBMIT.at(frame.width(), frame.height());
    if quote {
        println!("Минимум {} ₽ · {}", offer.prices.first, offer.item.summary(amount));
        return Ok(());
    }
    game.click_at(RUB_INPUT)?;
    sleep(Duration::from_millis(15));
    game.enter_price(amount, false)?;
    sleep(Duration::from_millis(25));
    let mut entered_at = Instant::now();
    let mut retried = false;
    let verify_item = |ocr: &mut OcrEngine, entered: &RgbImage| -> Result<(), String> {
        if !dialog::same_fields(&frame, entered, &SELECTION_FIELDS) {
            offer.item.verify(&read_selected_item(ocr, entered)?)?;
        }
        Ok(())
    };
    loop {
        let price_crop = game.capture_crop(price_bounds)?;
        let actual = price_field::read_amount(ocr, &price_crop)?;
        if actual == Some(amount) {
            let entered = game.full_frame()?;
            if dialog::submit_visible(ocr, &entered)? {
                verify_item(ocr, &entered)?;
                if !dialog::same_fields(&frame, &entered, &[RUB_ICON, RUB_ICON_TIGHT, RUB_GLYPH, OTHER_INPUTS[0], OTHER_INPUTS[1]]) {
                    read_requirements(ocr, &entered)?;
                }
                break;
            }
        }
        if !retried && actual != Some(amount) && entered_at.elapsed() >= Duration::from_millis(200) {
            let entered = game.full_frame()?;
            if dialog::submit_visible(ocr, &entered)? {
                verify_item(ocr, &entered)?;
                game.click_at(RUB_INPUT)?;
                sleep(Duration::from_millis(15));
                game.enter_price(amount, true)?;
                retried = true;
                entered_at = Instant::now();
                continue;
            }
        }
        if entered_at.elapsed() >= Duration::from_millis(1200) {
            return match actual {
                Some(value) if value == amount => Err("Кнопка «Разместить лот» не распознана. Сумма введена.".into()),
                Some(value) => Err(format!("В поле {value} ₽, ожидалось {amount} ₽. Лот не размещён.")),
                None => Err(format!("Не удалось сверить введённую цену {amount} ₽. Лот не размещён.")),
            };
        }
        sleep(Duration::from_millis(25));
    }
    game.click_at(SUBMIT)?;
    let clicked_at = Instant::now();
    sleep(Duration::from_millis(35));
    if game.check().is_ok() {
        unsafe { SetCursorPos(origin.0, origin.1) };
    }
    let is_open = loop {
        let visible = game.capture_crop(submit_bounds).and_then(|crop| dialog::submit_label(ocr, &crop)).unwrap_or(false);
        if !visible || clicked_at.elapsed() >= Duration::from_millis(250) {
            break visible;
        }
        sleep(Duration::from_millis(30));
    };
    if is_open {
        println!("Нажато «Разместить лот». Окно осталось открытым, проверьте ответ игры.");
    } else {
        println!("Команда размещения отправлена · {}", offer.item.summary(amount));
    }
    append_log(&format!("listing flow time={}ms", started.elapsed().as_millis()));
    Ok(())
}

pub fn sell_once(point: (i32, i32), gap_percent: u8) -> Result<(), String> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let game = Game::active()?;
    game.check()?;
    sell(&game, &mut None, false, point, gap_percent)
}

pub fn hover_once(quote: bool) -> Result<(), String> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    println!("{} включена на 60 секунд.", if quote { "Проверка цены" } else { "Автопродажа одного лота" });
    println!("Переключитесь в Tarkov и удерживайте курсор над одним предметом. Esc отменяет.");
    let start = Instant::now();
    let mut hover = None;
    let mut ocr = None;
    while start.elapsed() < Duration::from_secs(60) {
        if down(VK_ESCAPE) {
            return Err("Автопродажа отменена.".into());
        }
        let Ok(game) = Game::active() else {
            hover = None;
            sleep(Duration::from_millis(150));
            continue;
        };
        let pointer = capture::cursor().ok_or("Не удалось проверить положение курсора.")?;
        match &mut hover {
            None => hover = Some((pointer, Instant::now(), true)),
            Some((previous, since, tried)) if *previous != pointer => {
                *previous = pointer;
                *since = Instant::now();
                *tried = false;
            }
            Some((_, since, tried)) if !*tried && since.elapsed() >= Duration::from_millis(1300) => {
                *tried = true;
                if ocr.is_none() {
                    ocr = Some(OcrEngine::open(&assets()?)?);
                }
                let frame = game.full_frame()?;
                if cursor_item(&game, ocr.as_mut().expect("initialised OCR"), &frame, pointer).is_ok() {
                    return sell(&game, &mut ocr, quote, pointer, DEFAULT_PRICE_GAP);
                }
            }
            _ => {}
        }
        sleep(Duration::from_millis(85));
    }
    Err("За 60 секунд предмет под курсором не распознан.".into())
}

pub fn listen() -> Result<(), String> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    const HOTKEY: i32 = 1;
    if unsafe { RegisterHotKey(null_mut(), HOTKEY, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(VK_F8)) } == 0 {
        return Err(format!("Ctrl+Alt+F8 занято: {}", io::Error::last_os_error()));
    }
    struct Registered(i32);
    impl Drop for Registered {
        fn drop(&mut self) {
            unsafe { UnregisterHotKey(null_mut(), self.0) };
        }
    }
    let _registered = Registered(HOTKEY);
    let mut ocr = None;
    println!("Наведите курсор на предмет в Tarkov или откройте «Выставление лотов».");
    println!("Ctrl+Alt+F8 — выставить лот по действующим предложениям. Esc отменяет.");
    let mut message: MSG = unsafe { zeroed() };
    loop {
        match unsafe { GetMessageW(&mut message, null_mut(), WM_HOTKEY, WM_HOTKEY) } {
            -1 => return Err(io::Error::last_os_error().to_string()),
            0 => return Ok(()),
            _ if message.message == WM_HOTKEY && message.wParam == HOTKEY as usize => {
                println!("Ctrl+Alt+F8 получено.");
                let result = Game::active().and_then(|game| {
                    let origin = capture::cursor().ok_or("Не удалось проверить положение курсора.")?;
                    sell(&game, &mut ocr, false, origin, DEFAULT_PRICE_GAP)
                });
                if let Err(error) = result {
                    eprintln!("{error}");
                }
                // Discard presses queued while a sale was already running.
                while unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &mut message, null_mut(), WM_HOTKEY, WM_HOTKEY, windows_sys::Win32::UI::WindowsAndMessaging::PM_REMOVE,
                ) } != 0 {}
            }
            _ => {}
        }
    }
}
