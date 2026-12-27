//! 其他系统没有 GPU 占内存的问题，山和 XHot 一直画在窗口里。

use gpui::{App, Hsla, TransformationMatrix, Window};

use super::sprite::{Canvas, Sprite};

pub enum Layers {}

impl Layers {
    pub fn attach(_: &Window) -> Option<Self> {
        None
    }

    pub fn show(&mut self, _: &Window, _: &App, _: impl FnOnce(&mut Canvas)) {
        match *self {}
    }

    pub fn hide(&mut self) {
        match *self {}
    }
}

pub struct Pen<'a>(&'a mut Layers);

impl Pen<'_> {
    pub fn sprite(&mut self, _: &Sprite, _: TransformationMatrix, _: Hsla) {
        match *self.0 {}
    }

    pub fn line(&mut self, _: &[(f32, f32)], _: f32, _: Hsla) {
        match *self.0 {}
    }
}
