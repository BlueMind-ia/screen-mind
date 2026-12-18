//! Utilidades compartidas: cadenas anchas, monitores y mediciones de tiempo.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::*;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[derive(Clone, Debug)]
pub struct Monitor {
    pub label: String,
    pub rect: RECT,
    pub adapter: u32,
    pub output: u32,
}

impl Monitor {
    pub fn width(&self) -> i32 {
        self.rect.right - self.rect.left
    }
    pub fn height(&self) -> i32 {
        self.rect.bottom - self.rect.top
    }
}

/// Lista los monitores conectados al escritorio, en el orden de DXGI.
pub fn monitors() -> Vec<Monitor> {
    let mut list = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return list;
        };
        let mut ai = 0;
        while let Ok(adapter) = factory.EnumAdapters1(ai) {
            let mut oi = 0;
            while let Ok(output) = adapter.EnumOutputs(oi) {
                if let Ok(desc) = output.GetDesc() {
                    if desc.AttachedToDesktop.as_bool() {
                        let rect = desc.DesktopCoordinates;
                        let n = list.len() + 1;
                        list.push(Monitor {
                            label: format!(
                                "Pantalla {} ({}x{})",
                                n,
                                rect.right - rect.left,
                                rect.bottom - rect.top
                            ),
                            rect,
                            adapter: ai,
                            output: oi,
                        });
                    }
                }
                oi += 1;
            }
            ai += 1;
        }
    }
    list
}

pub fn ok_or_first<T: Clone>(v: &[T], idx: usize) -> Option<T> {
    v.get(idx).or_else(|| v.first()).cloned()
}
