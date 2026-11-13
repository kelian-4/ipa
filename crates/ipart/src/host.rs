use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};
use std::sync::{Arc, Mutex};

pub enum Input {
    Down(f64, f64),
    Move(f64, f64),
    Up(f64, f64),
    Char(char),
}

pub trait Driver {
    fn resize(&mut self, w: usize, h: usize) -> Result<(), String>;
    fn poll(&mut self) -> Option<Vec<Input>>;
    fn present(&mut self, buf: &[u32]);
}

struct Typed(Arc<Mutex<Vec<char>>>);

impl minifb::InputCallback for Typed {
    fn add_char(&mut self, c: u32) {
        if let Some(ch) = char::from_u32(c) { self.0.lock().unwrap().push(ch); }
    }
}

pub struct X11Driver {
    title: String,
    win: Option<Window>,
    size: (usize, usize),
    chars: Arc<Mutex<Vec<char>>>,
    was_down: bool,
    last: (f64, f64),
}

impl X11Driver {
    pub fn new(title: &str) -> X11Driver {
        X11Driver { title: title.to_string(), win: None, size: (0, 0), chars: Arc::new(Mutex::new(Vec::new())), was_down: false, last: (0.0, 0.0) }
    }
}

impl Driver for X11Driver {
    fn resize(&mut self, w: usize, h: usize) -> Result<(), String> {
        let mut win = Window::new(&self.title, w, h, WindowOptions::default()).map_err(|e| e.to_string())?;
        win.set_target_fps(60);
        win.set_input_callback(Box::new(Typed(self.chars.clone())));
        self.win = Some(win);
        self.size = (w, h);
        Ok(())
    }

    fn poll(&mut self) -> Option<Vec<Input>> {
        let win = self.win.as_ref()?;
        if !win.is_open() || win.is_key_down(Key::Escape) { return None; }
        let mut out = Vec::new();
        let down = win.get_mouse_down(MouseButton::Left);
        if let Some((mx, my)) = win.get_mouse_pos(MouseMode::Clamp).map(|(a, b)| (a as f64, b as f64)) {
            if down && !self.was_down { out.push(Input::Down(mx, my)); }
            else if down && (mx, my) != self.last { out.push(Input::Move(mx, my)); }
            else if !down && self.was_down { out.push(Input::Up(mx, my)); }
            self.last = (mx, my);
        }
        self.was_down = down;
        out.extend(std::mem::take(&mut *self.chars.lock().unwrap()).into_iter().map(Input::Char));
        Some(out)
    }

    fn present(&mut self, buf: &[u32]) {
        let (w, h) = self.size;
        if let Some(win) = self.win.as_mut() { win.update_with_buffer(buf, w, h).ok(); }
    }
}
