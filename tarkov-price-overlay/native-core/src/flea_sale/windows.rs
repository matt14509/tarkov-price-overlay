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
        self.send_mouse_at(point, mouse_input(0, 0, press))?;
        sleep(Duration::from_millis(55));
        let release = mouse_input(0, 0, release);
        self.send_mouse_at(point, release).inspect_err(|_| {
            let _ = send(&[release]);
        })
    }

    fn send_mouse_at(&self, point: POINT, button: INPUT) -> Result<(), String> {
        self.check()?;
        if unsafe { process(WindowFromPoint(point)) } != self.pid {
            return Err("Элемент игры перекрыт другим окном.".into());
        }
        let movement = absolute_mouse_move(point)?;
        send(&[movement, button])
    }

    fn click_at(&self, layout: dialog::Layout, area: Area) -> Result<(), String> {
        let bounds = layout.area(area, (self.bounds.width, self.bounds.height)).ok_or("Элемент окна выставления лотов вышел за пределы кадра.")?;
        self.click(self.screen_point(dialog::center(bounds)))
    }

    fn enter_price(&self, amount: u32) -> Result<(), String> {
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

fn open_from_cursor(game: &Game, ocr: &mut OcrEngine, before: &RgbImage, origin: (i32, i32)) -> Result<(RgbImage, dialog::Layout, String), String> {
    let point = game.bounds.client_point(origin).ok_or("Наведите курсор на предмет в окне Tarkov.")?;
    let row = context::offer_row(before.dimensions(), point).map(|bounds| (bounds, context::crop(before, bounds)));
    let regions = context::menu_regions(before.dimensions(), point);
    let originals = regions.map(|bounds| context::crop(before, bounds));
    game.click_button(POINT { x: origin.0, y: origin.1 }, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)?;
    let started = Instant::now();
    sleep(Duration::from_millis(45));
    let first = if let Some((bounds, original)) = row {
        context::read_offer_row(ocr, &original, &game.capture_crop(bounds)?, bounds)?
    } else {
        None
    };
    let mut command = first;
    while command.is_none() {
        let wide = started.elapsed() >= Duration::from_millis(140);
        let index = usize::from(wide);
        let bounds = regions[index];
        let frame = game.capture_crop(bounds)?;
        command = context::read_menu(ocr, &originals[index], &frame, bounds)?;
        if command.is_some() {
            break;
        }
        if started.elapsed() >= Duration::from_secs(2) {
            return Err(context::MENU_MISSING.into());
        }
        sleep(Duration::from_millis(if wide { 85 } else { 35 }));
    }
    game.click(game.screen_point(command.ok_or(context::MENU_MISSING)?))?;
    let started = Instant::now();
    let mut last_failure: Option<(RgbImage, String)> = None;
    let (layout, mut frame) = loop {
        let frame = game.full_frame()?;
        if let Some((previous, error)) = &last_failure {
            if !dialog::changed_outside_menu(previous, &frame, regions[1]) {
                if started.elapsed() >= Duration::from_secs(8) {
                    return Err(error.to_owned());
                }
                sleep(Duration::from_millis(120));
                continue;
            }
        } else if started.elapsed() < Duration::from_secs(2) && !dialog::changed_outside_menu(before, &frame, regions[1]) {
            sleep(Duration::from_millis(120));
            continue;
        }
        let error = match dialog::find(ocr, &frame, dialog::Search::AfterMenu) {
            Ok(Some(layout)) => break (layout, frame),
            Ok(None) => dialog::NOT_FOUND.to_owned(),
            Err(error) => error,
        };
        // A slow OCR pass can finish long after the captured frame was taken.
        if last_failure.is_some() && started.elapsed() >= Duration::from_secs(8) {
            return Err(error);
        }
        last_failure = Some((frame, error));
        sleep(Duration::from_millis(120));
    };
    let selected_at = Instant::now();
    loop {
        match read_selected_item(ocr, &frame, layout) {
            Ok(selected) => return Ok((frame, layout, selected)),
            Err(error) if selected_at.elapsed() >= Duration::from_secs(2) => return Err(error),
            Err(_) => {}
        }
        sleep(Duration::from_millis(120));
        frame = game.full_frame()?;
    }
}

fn cursor_item(game: &Game, ocr: &mut OcrEngine, frame: &RgbImage, origin: (i32, i32)) -> Result<String, String> {
    let point = game.bounds.client_point(origin).ok_or("Наведите курсор на предмет в окне Tarkov.")?;
    context::hovered_item(ocr, frame, point)
}

fn sell(game: &Game, ocr: &mut OcrEngine, quote: bool, origin: (i32, i32)) -> Result<(), String> {
    let started = Instant::now();
    while [VK_CONTROL, VK_MENU, VK_F8].into_iter().any(down) {
        game.check()?;
        if started.elapsed() > Duration::from_secs(2) {
            return Err("Отпустите Ctrl+Alt+F8.".into());
        }
        sleep(Duration::from_millis(20));
    }
    let frame = game.full_frame()?;
    let (mut frame, layout, item) = if let Some(layout) = dialog::find(ocr, &frame, dialog::Search::Preflight)? {
        let selected = read_selected_item(ocr, &frame, layout)?;
        (frame, layout, selected)
    } else {
        open_from_cursor(game, ocr, &frame, origin)?
    };
    let started = Instant::now();
    let minimum = loop {
        if let Some(minimum) = read_minimum(ocr, &frame, layout)? {
            break minimum;
        }
        if started.elapsed() >= Duration::from_millis(1600) {
            return Err("Не удалось прочитать «МИН.» с ценой в рублях. Лот не размещён.".into());
        }
        sleep(Duration::from_millis(65));
        frame = game.full_frame()?;
    };
    let offer = Offer { item, minimum };
    let amount = price_for(offer.minimum)?;
    read_requirements(ocr, &frame, layout)?;
    let price_bounds = layout.area(PRICE_TEXT, frame.dimensions()).ok_or("Не удалось определить поле цены лота.")?;
    game.click_at(layout, MINIMUM_LINK)?;
    let clicked_at = Instant::now();
    sleep(Duration::from_millis(65));
    loop {
        let filled = game.capture_crop(price_bounds)?;
        if price_field::read_amount(ocr, &filled)? == Some(offer.minimum) {
            break;
        }
        if clicked_at.elapsed() >= Duration::from_millis(1200) {
            return Err("Цена из «МИН.» не совпала с подставленной суммой. Лот не размещён.".into());
        }
        sleep(Duration::from_millis(55));
    }
    if quote {
        println!("{} · минимум из игры {} ₽ · цена лота {amount} ₽", offer.item, offer.minimum);
        return Ok(());
    }
    game.click_at(layout, RUB_INPUT)?;
    sleep(Duration::from_millis(45));
    game.enter_price(amount)?;
    sleep(Duration::from_millis(85));
    let started = Instant::now();
    loop {
        let entered = game.full_frame()?;
        let actual = price_field::read_amount(ocr, &context::crop(&entered, price_bounds))?;
        let ready = actual == Some(amount) && dialog::submit_visible(ocr, &entered, layout)?;
        if ready {
            if let Some(minimum) = read_minimum(ocr, &entered, layout)? {
                if minimum != offer.minimum {
                    return Err("Минимальная цена изменилась. Лот не размещён.".into());
                }
                let verified = read_selected_item(ocr, &entered, layout)?;
                if !context::same_item_name(&offer.item, &verified) {
                    return Err("Выбранный предмет изменился. Лот не размещён.".into());
                }
                read_requirements(ocr, &entered, layout)?;
                break;
            }
        }
        if started.elapsed() >= Duration::from_millis(1200) {
            return match actual {
                _ if ready => Err("Не удалось повторно сверить «МИН.». Лот не размещён.".into()),
                Some(value) if value == amount => Err("Кнопка «Разместить лот» не распознана. Сумма введена.".into()),
                Some(value) => Err(format!("В поле {value} ₽, ожидалось {amount} ₽. Лот не размещён.")),
                None => Err(format!("Не удалось сверить введённую цену {amount} ₽. Лот не размещён.")),
            };
        }
        sleep(Duration::from_millis(100));
    }
    game.click_at(layout, SUBMIT)?;
    sleep(Duration::from_millis(350));
    let is_open = game.full_frame().and_then(|frame| dialog::submit_visible(ocr, &frame, layout)).unwrap_or(false);
    if game.check().is_ok() {
        unsafe { SetCursorPos(origin.0, origin.1) };
    }
    if is_open {
        println!("Нажато «Разместить лот». Окно осталось открытым, проверьте ответ игры.");
    } else {
        println!("Команда размещения отправлена · {} · {amount} ₽", offer.item);
    }
    Ok(())
}

pub fn sell_once(point: (i32, i32)) -> Result<(), String> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let game = Game::active()?;
    game.check()?;
    let mut ocr = OcrEngine::open(&assets()?)?;
    game.check()?;
    sell(&game, &mut ocr, false, point)
}

pub fn hover_once(quote: bool) -> Result<(), String> {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    println!("{} включена на 60 секунд.", if quote { "Проверка цены" } else { "Автопродажа одного предмета" });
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
                let ocr = ocr.as_mut().expect("initialised OCR");
                let frame = game.full_frame()?;
                if cursor_item(&game, ocr, &frame, pointer).is_ok() {
                    return sell(&game, ocr, quote, pointer);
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
    let models = assets()?;
    let mut ocr = None;
    println!("Наведите курсор на предмет в Tarkov или откройте «Выставление лотов».");
    println!("Ctrl+Alt+F8 — создать лот на 1 ₽ дешевле минимума. Esc отменяет.");
    let mut message: MSG = unsafe { zeroed() };
    loop {
        match unsafe { GetMessageW(&mut message, null_mut(), WM_HOTKEY, WM_HOTKEY) } {
            -1 => return Err(io::Error::last_os_error().to_string()),
            0 => return Ok(()),
            _ if message.message == WM_HOTKEY && message.wParam == HOTKEY as usize => {
                println!("Ctrl+Alt+F8 получено.");
                let result = Game::active().and_then(|game| {
                    if ocr.is_none() {
                        ocr = Some(OcrEngine::open(&models)?);
                    }
                    let origin = capture::cursor().ok_or("Не удалось проверить положение курсора.")?;
                    sell(&game, ocr.as_mut().expect("initialised OCR"), false, origin)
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
