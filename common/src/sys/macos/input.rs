use std::time::Duration;

use anyhow::{anyhow, Result};
use core_graphics::event::{CGEvent, CGEventTapLocation, CGEventType, CGKeyCode, CGMouseButton};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;

use super::InputMode;
use crate::window::{client_rect_on_screen, owner_pid, Handle};

const KEY_ESCAPE: CGKeyCode = 53;

pub struct Input {
    top: Handle,
    mode: InputMode,
}

fn source() -> Result<CGEventSource> {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .map_err(|_| anyhow!("could not create an input event source"))
}

impl Input {
    pub fn new(top: Handle, _surface: Handle, mode: InputMode) -> Self {
        if crate::os::missing_permissions().is_some_and(|m| m.contains(&"Accessibility")) {
            crate::say!(
                "[input] clicks need Accessibility: allow this app in System Settings > Privacy & Security > Accessibility"
            );
        }
        Self { top, mode }
    }

    fn to_screen(&self, nx: f64, ny: f64) -> Result<CGPoint> {
        let r = client_rect_on_screen(self.top)?;
        let x = r.left as f64 + nx.clamp(0.0, 1.0) * (r.width - 1) as f64;
        let y = r.top as f64 + ny.clamp(0.0, 1.0) * (r.height - 1) as f64;
        Ok(CGPoint::new(x.round(), y.round()))
    }

    fn send(&self, event: CGEvent) {
        match (self.mode, owner_pid(self.top)) {
            (InputMode::Background, Some(pid)) => event.post_to_pid(pid),
            _ => event.post(CGEventTapLocation::HID),
        }
    }

    fn mouse(&self, kind: CGEventType, at: CGPoint) -> Result<()> {
        let event = CGEvent::new_mouse_event(source()?, kind, at, CGMouseButton::Left)
            .map_err(|_| anyhow!("could not create a mouse event"))?;
        self.send(event);
        Ok(())
    }

    fn key(&self, code: CGKeyCode, down: bool) -> Result<()> {
        let event =
            CGEvent::new_keyboard_event(source()?, code, down).map_err(|_| anyhow!("could not create a key event"))?;
        self.send(event);
        Ok(())
    }

    pub fn activate(&self) {}

    pub fn click(&self, nx: f64, ny: f64) -> Result<()> {
        let at = self.to_screen(nx, ny)?;
        self.mouse(CGEventType::MouseMoved, at)?;
        std::thread::sleep(Duration::from_millis(20));
        self.mouse(CGEventType::LeftMouseDown, at)?;
        std::thread::sleep(Duration::from_millis(40));
        self.mouse(CGEventType::LeftMouseUp, at)
    }

    pub fn escape(&self) -> Result<()> {
        crate::stop::ignore_keys_for(Duration::from_millis(300));
        self.key(KEY_ESCAPE, true)?;
        std::thread::sleep(Duration::from_millis(50));
        self.key(KEY_ESCAPE, false)
    }

    pub fn drag(&self, from: (f64, f64), to: (f64, f64), duration: Duration) -> Result<()> {
        const STEPS: u32 = 15;
        let a = self.to_screen(from.0, from.1)?;
        let b = self.to_screen(to.0, to.1)?;
        self.mouse(CGEventType::MouseMoved, a)?;
        std::thread::sleep(Duration::from_millis(50));
        self.mouse(CGEventType::LeftMouseDown, a)?;
        let mut last = a;
        for i in 1..=STEPS {
            std::thread::sleep(duration / STEPS);
            let t = i as f64 / STEPS as f64;
            last = CGPoint::new((a.x + (b.x - a.x) * t).round(), (a.y + (b.y - a.y) * t).round());
            if let Err(e) = self.mouse(CGEventType::LeftMouseDragged, last) {
                let _ = self.mouse(CGEventType::LeftMouseUp, last);
                return Err(e);
            }
        }
        std::thread::sleep(Duration::from_millis(80));
        self.mouse(CGEventType::LeftMouseUp, last)
    }
}
