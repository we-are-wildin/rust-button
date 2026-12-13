#![windows_subsystem = "windows"]

use std::f32::consts::TAU;
use std::mem::zeroed;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_RETURN, VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// The explosion. Baked into the exe so there's nothing to lose.
static BOOM: &[u8] = include_bytes!("../assets/boom.wav");

// How fragile it is: this many clicks inside this many milliseconds and it's over.
const SPAM_CLICKS: usize = 8;
const SPAM_WINDOW_MS: u64 = 2000;
// Explosion animation, then rubble, then it rebuilds itself.
const EXPLODE_MS: u64 = 1800;
const BROKEN_MS: u64 = 2200;
const PARTS: usize = 44;

type Rgb = (u8, u8, u8);
const BG: Rgb = (0x1F, 0x1F, 0x1F);
const RUST: Rgb = (0xB7, 0x41, 0x0E);
const HOT: Rgb = (0xFF, 0x6A, 0x1A);
const PALETTE: [Rgb; 5] = [
    (0xB7, 0x41, 0x0E),
    (0x8F, 0x32, 0x09),
    (0xD2, 0x69, 0x1E),
    (0x6B, 0x2A, 0x0A),
    (0xE0, 0x7B, 0x39),
];
// Cracks (in button-relative coordinates) that appear as damage builds up.
const CRACKS: [&[(f32, f32)]; 5] = [
    &[(0.50, 0.0), (0.46, 0.22), (0.55, 0.40), (0.49, 0.58), (0.57, 0.78), (0.52, 1.0)],
    &[(0.46, 0.22), (0.30, 0.30), (0.22, 0.52)],
    &[(0.55, 0.40), (0.72, 0.46), (0.84, 0.66)],
    &[(0.49, 0.58), (0.35, 0.72), (0.28, 0.92)],
    &[(0.57, 0.78), (0.74, 0.84), (0.90, 0.80)],
];

fn rgb(c: Rgb) -> COLORREF {
    c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn tick() -> u64 {
    unsafe { GetTickCount64() }
}

fn dpi_y() -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
        ReleaseDC(null_mut(), dc);
        if dpi > 0 { dpi } else { 96 }
    }
}

unsafe fn fill(dc: HDC, r: RECT, c: Rgb) {
    let b = CreateSolidBrush(rgb(c));
    FillRect(dc, &r, b);
    DeleteObject(b);
}

unsafe fn round(dc: HDC, r: RECT, rad: i32, fill_c: Rgb, edge_c: Rgb, edge_w: i32) {
    let pen = CreatePen(PS_SOLID, edge_w, rgb(edge_c));
    let br = CreateSolidBrush(rgb(fill_c));
    let op = SelectObject(dc, pen);
    let ob = SelectObject(dc, br);
    RoundRect(dc, r.left, r.top, r.right, r.bottom, rad, rad);
    SelectObject(dc, op);
    SelectObject(dc, ob);
    DeleteObject(pen);
    DeleteObject(br);
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Exploding,
    Broken,
}

#[derive(Clone, Copy)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    col: usize,
}

struct App {
    phase: Phase,
    since: u64,
    last: u64,
    clicks: [u64; SPAM_CLICKS],
    head: usize,
    pressed: bool,
    shaking: bool,
    seed: u32,
    w: i32,
    h: i32,
    scale: f32,
    font_big: HFONT,
    font_msg: HFONT,
    parts: [Particle; PARTS],
}

static mut APP: App = App::new();

fn app() -> &'static mut App {
    unsafe { &mut *std::ptr::addr_of_mut!(APP) }
}

impl App {
    const fn new() -> Self {
        App {
            phase: Phase::Idle,
            since: 0,
            last: 0,
            clicks: [0; SPAM_CLICKS],
            head: 0,
            pressed: false,
            shaking: false,
            seed: 2463534242,
            w: 460,
            h: 300,
            scale: 1.0,
            font_big: null_mut(),
            font_msg: null_mut(),
            parts: [Particle { x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, size: 0.0, col: 0 }; PARTS],
        }
    }

    fn rnd(&mut self) -> f32 {
        let mut x = self.seed;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.seed = x;
        (x >> 8) as f32 / 16777216.0
    }

    unsafe fn init(&mut self, hwnd: HWND) {
        let dpi = dpi_y();
        self.scale = dpi as f32 / 96.0;
        let face = wide("Segoe UI");
        self.font_big = CreateFontW(-(22 * dpi / 72), 0, 0, 0, 700, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        self.font_msg = CreateFontW(-(14 * dpi / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        self.seed ^= (tick() as u32) | 1;
        self.last = tick();
        SetTimer(hwnd, 1, 15, None);
    }

    fn button_rect(&self) -> RECT {
        let bw = (220.0 * self.scale) as i32;
        let bh = (84.0 * self.scale) as i32;
        let l = (self.w - bw) / 2;
        let t = (self.h - bh) / 2;
        RECT { left: l, top: t, right: l + bw, bottom: t + bh }
    }

    fn hit(&self, x: i32, y: i32) -> bool {
        let r = self.button_rect();
        x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    /// 0.0 = calm, 1.0 = one click from disaster.
    fn damage(&self, now: u64) -> f32 {
        let n = self
            .clicks
            .iter()
            .filter(|&&t| t != 0 && now.saturating_sub(t) <= SPAM_WINDOW_MS)
            .count();
        n as f32 / SPAM_CLICKS as f32
    }

    unsafe fn click(&mut self) {
        if self.phase != Phase::Idle {
            return;
        }
        let now = tick();
        self.clicks[self.head] = now;
        self.head = (self.head + 1) % SPAM_CLICKS;
        let oldest = self.clicks[self.head];
        if oldest != 0 && now.saturating_sub(oldest) <= SPAM_WINDOW_MS {
            self.explode(now);
        }
    }

    unsafe fn explode(&mut self, now: u64) {
        self.phase = Phase::Exploding;
        self.since = now;
        self.clicks = [0; SPAM_CLICKS];
        self.pressed = false;
        self.shaking = false;

        let s = self.scale;
        let r = self.button_rect();
        let cx = (r.left + r.right) as f32 / 2.0;
        let cy = (r.top + r.bottom) as f32 / 2.0;
        let bw = (r.right - r.left) as f32;
        let bh = (r.bottom - r.top) as f32;
        for i in 0..PARTS {
            let ang = self.rnd() * TAU;
            let sp = (3.0 + self.rnd() * 11.0) * s;
            let x = cx + (self.rnd() - 0.5) * bw * 0.9;
            let y = cy + (self.rnd() - 0.5) * bh * 0.9;
            let size = (6.0 + self.rnd() * 16.0) * s;
            let col = ((self.rnd() * PALETTE.len() as f32) as usize).min(PALETTE.len() - 1);
            self.parts[i] = Particle {
                x,
                y,
                vx: ang.cos() * sp,
                vy: ang.sin() * sp - 5.0 * s,
                size,
                col,
            };
        }

        PlaySoundW(BOOM.as_ptr() as *const u16, null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }

    unsafe fn frame(&mut self, hwnd: HWND) {
        let now = tick();
        let dt = (now.saturating_sub(self.last) as f32 / 16.667).clamp(0.0, 3.0);
        self.last = now;
        let s = self.scale;
        let elapsed = now.saturating_sub(self.since);

        match self.phase {
            Phase::Idle => {
                let d = self.damage(now);
                if d > 0.0 || self.shaking {
                    InvalidateRect(hwnd, null(), 0);
                }
                self.shaking = d > 0.0;
            }
            Phase::Exploding => {
                for p in self.parts.iter_mut() {
                    p.vy += 0.55 * s * dt;
                    p.x += p.vx * dt;
                    p.y += p.vy * dt;
                    p.vx *= 0.995;
                }
                if elapsed >= EXPLODE_MS {
                    self.phase = Phase::Broken;
                }
                InvalidateRect(hwnd, null(), 0);
            }
            Phase::Broken => {
                if elapsed >= EXPLODE_MS + BROKEN_MS {
                    self.phase = Phase::Idle;
                    self.shaking = false;
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
    }

    unsafe fn paint(&mut self, hwnd: HWND) {
        let mut ps: PAINTSTRUCT = zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if self.w > 0 && self.h > 0 {
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, self.w, self.h);
            let old = SelectObject(mem, bmp);
            self.render(mem);
            BitBlt(hdc, 0, 0, self.w, self.h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
        EndPaint(hwnd, &ps);
    }

    unsafe fn render(&mut self, dc: HDC) {
        let now = tick();
        let (w, h, s) = (self.w, self.h, self.scale);
        let t_ms = now.saturating_sub(self.since);

        // Background, with a flash at the moment of detonation.
        let mut bg = BG;
        if self.phase == Phase::Exploding && t_ms < 220 {
            bg = lerp((0xFF, 0xE2, 0xB0), BG, t_ms as f32 / 220.0);
        }
        fill(dc, RECT { left: 0, top: 0, right: w, bottom: h }, bg);

        match self.phase {
            Phase::Idle => {
                let d = self.damage(now);
                let amp = if d > 0.3 { (d - 0.3) * 9.0 * s } else { 0.0 };
                let ox = ((self.rnd() - 0.5) * 2.0 * amp) as i32;
                let oy = ((self.rnd() - 0.5) * 2.0 * amp) as i32;
                let mut r = self.button_rect();
                r.left += ox;
                r.right += ox;
                r.top += oy;
                r.bottom += oy;
                self.draw_button(dc, r, d, self.pressed);
            }
            Phase::Exploding => {
                let mut ox = 0.0;
                let mut oy = 0.0;
                if t_ms < 450 {
                    let amp = 12.0 * s * (1.0 - t_ms as f32 / 450.0);
                    ox = (self.rnd() - 0.5) * 2.0 * amp;
                    oy = (self.rnd() - 0.5) * 2.0 * amp;
                }
                let brushes: Vec<HBRUSH> = PALETTE.iter().map(|&c| CreateSolidBrush(rgb(c))).collect();
                let k = 1.0 - 0.5 * (t_ms as f32 / EXPLODE_MS as f32).min(1.0);
                for p in self.parts.iter() {
                    let sz = p.size * k;
                    let rc = RECT {
                        left: (p.x + ox) as i32,
                        top: (p.y + oy) as i32,
                        right: (p.x + ox + sz) as i32 + 1,
                        bottom: (p.y + oy + sz) as i32 + 1,
                    };
                    FillRect(dc, &rc, brushes[p.col]);
                }
                for b in brushes {
                    DeleteObject(b);
                }
            }
            Phase::Broken => {
                let rebuilding = t_ms + 900 >= EXPLODE_MS + BROKEN_MS;
                let msg = wide(if rebuilding { "rebuilding\u{2026}" } else { "you broke it." });
                SetBkMode(dc, TRANSPARENT as i32);
                let of = SelectObject(dc, self.font_msg);
                SetTextColor(dc, rgb((0xA8, 0x9C, 0x92)));
                let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
                DrawTextW(dc, msg.as_ptr(), -1, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SelectObject(dc, of);
            }
        }
    }

    unsafe fn draw_button(&self, dc: HDC, mut r: RECT, damage: f32, pressed: bool) {
        let s = self.scale;
        let rad = (22.0 * s) as i32;
        let edge_w = ((2.0 * s) as i32).max(1);
        let black = (0, 0, 0);
        // Overheats toward orange as you get closer to breaking it.
        let base = lerp(RUST, HOT, damage);
        let (fill_c, edge_c) = if pressed {
            (lerp(base, black, 0.25), lerp(base, black, 0.6))
        } else {
            (base, lerp(base, black, 0.5))
        };

        if pressed {
            let d = (3.0 * s) as i32;
            r.top += d;
            r.bottom += d;
        } else {
            let d = (5.0 * s) as i32;
            let sh = RECT { left: r.left, top: r.top + d, right: r.right, bottom: r.bottom + d };
            round(dc, sh, rad, (0x0B, 0x0B, 0x0B), (0x0B, 0x0B, 0x0B), 1);
        }
        round(dc, r, rad, fill_c, edge_c, edge_w);

        let bw = (r.right - r.left) as f32;
        let bh = (r.bottom - r.top) as f32;

        // Everything below stays inside the rounded outline.
        let rgn = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
        SelectClipRgn(dc, rgn);

        // Top highlight.
        let pen = CreatePen(PS_SOLID, edge_w, rgb(lerp(base, (0xFF, 0xD0, 0xA0), 0.35)));
        let op = SelectObject(dc, pen);
        let hy = r.top + (5.0 * s) as i32;
        MoveToEx(dc, r.left + rad, hy, null_mut());
        LineTo(dc, r.right - rad, hy);
        SelectObject(dc, op);
        DeleteObject(pen);

        // Rust speckles. Fixed seed so they don't dance around every frame.
        let dark = CreateSolidBrush(rgb(lerp(base, black, 0.35)));
        let light = CreateSolidBrush(rgb(lerp(base, (0xFF, 0xB0, 0x70), 0.3)));
        let mut sd: u32 = 0x9E3779B9;
        let mut next = || {
            sd = sd.wrapping_mul(1664525).wrapping_add(1013904223);
            (sd >> 8) as f32 / 16777216.0
        };
        for i in 0..56 {
            let x = r.left as f32 + next() * bw;
            let y = r.top as f32 + next() * bh;
            let sz = (1.5 + next() * 4.0) * s;
            let sr = RECT {
                left: x as i32,
                top: y as i32,
                right: (x + sz) as i32 + 1,
                bottom: (y + sz * 0.8) as i32 + 1,
            };
            FillRect(dc, &sr, if i % 3 == 0 { light } else { dark });
        }
        DeleteObject(dark);
        DeleteObject(light);

        // Cracks.
        let n = ((damage * 5.0) as usize).min(CRACKS.len());
        if n > 0 {
            let pen = CreatePen(PS_SOLID, edge_w, rgb((0x24, 0x0E, 0x04)));
            let op = SelectObject(dc, pen);
            for c in CRACKS.iter().take(n) {
                for (i, &(px, py)) in c.iter().enumerate() {
                    let x = r.left + (px * bw) as i32;
                    let y = r.top + (py * bh) as i32;
                    if i == 0 {
                        MoveToEx(dc, x, y, null_mut());
                    } else {
                        LineTo(dc, x, y);
                    }
                }
            }
            SelectObject(dc, op);
            DeleteObject(pen);
        }

        SelectClipRgn(dc, null_mut());
        DeleteObject(rgn);

        // Label.
        let text = wide("Rust");
        SetBkMode(dc, TRANSPARENT as i32);
        let of = SelectObject(dc, self.font_big);
        let mut shadow = RECT { left: r.left + 1, top: r.top + 2, right: r.right + 1, bottom: r.bottom + 2 };
        SetTextColor(dc, rgb((0x3A, 0x14, 0x04)));
        DrawTextW(dc, text.as_ptr(), -1, &mut shadow, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SetTextColor(dc, rgb((0xF6, 0xE7, 0xD8)));
        DrawTextW(dc, text.as_ptr(), -1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        SelectObject(dc, of);
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp as u32 & 0xFFFF) as u16 as i16 as i32;
    let y = ((lp as u32 >> 16) & 0xFFFF) as u16 as i16 as i32;
    (x, y)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let a = app();
    match msg {
        WM_CREATE => {
            a.init(hwnd);
            0
        }
        WM_SIZE => {
            let (w, h) = lparam_xy(lp);
            a.w = w;
            a.h = h;
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            a.paint(hwnd);
            0
        }
        WM_TIMER => {
            a.frame(hwnd);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lp);
            if a.phase == Phase::Idle && a.hit(x, y) {
                a.pressed = true;
                SetCapture(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            if a.pressed {
                let (x, y) = lparam_xy(lp);
                a.pressed = false;
                ReleaseCapture();
                if a.hit(x, y) {
                    a.click();
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYDOWN => {
            let key = wp as u16;
            let is_repeat = (lp & (1 << 30)) != 0;
            if (key == VK_SPACE || key == VK_RETURN) && !is_repeat && a.phase == Phase::Idle {
                a.pressed = true;
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_KEYUP => {
            let key = wp as u16;
            if (key == VK_SPACE || key == VK_RETURN) && a.pressed {
                a.pressed = false;
                a.click();
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    unsafe {
        SetProcessDPIAware();

        let hinst = GetModuleHandleW(null());
        let class = wide("RustButton");
        let icon = LoadIconW(hinst, 1 as *const u16);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: icon,
        };
        RegisterClassExW(&wc);

        // Fixed-size window: no resizing, no maximizing. It's a button.
        let scale = dpi_y() as f32 / 96.0;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: (460.0 * scale) as i32,
            bottom: (300.0 * scale) as i32,
        };
        AdjustWindowRectEx(&mut r, style, 0, 0);
        let (ww, wh) = (r.right - r.left, r.bottom - r.top);
        let x = (GetSystemMetrics(SM_CXSCREEN) - ww) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - wh) / 2;

        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Rust Button").as_ptr(),
            style | WS_VISIBLE,
            x,
            y,
            ww,
            wh,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
