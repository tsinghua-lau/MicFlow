// 热键配置类型定义
// 支持单修饰键和组合键

use rdev::Key;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::hash::Hash;

/// 修饰键类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierKey {
    #[serde(rename = "meta_left", alias = "meta")]
    MetaLeft,
    #[serde(rename = "meta_right")]
    MetaRight,
    #[serde(rename = "alt_left", alias = "alt")]
    AltLeft,
    #[serde(rename = "alt_right")]
    AltRight,
    #[serde(rename = "control_left", alias = "control")]
    ControlLeft,
    #[serde(rename = "control_right")]
    ControlRight,
    #[serde(rename = "shift_left", alias = "shift")]
    ShiftLeft,
    #[serde(rename = "shift_right")]
    ShiftRight,
    #[serde(rename = "fn")]
    Fn,
}

/// 常规键类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RegularKey {
    // 字母键
    KeyA,
    KeyB,
    KeyC,
    KeyD,
    KeyE,
    KeyF,
    KeyG,
    KeyH,
    KeyI,
    KeyJ,
    KeyK,
    KeyL,
    KeyM,
    KeyN,
    KeyO,
    KeyP,
    KeyQ,
    KeyR,
    KeyS,
    KeyT,
    KeyU,
    KeyV,
    KeyW,
    KeyX,
    KeyY,
    KeyZ,
    // 数字键
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    // 功能键
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // 特殊键
    Space,
    Return,
    Tab,
    Escape,
    Backspace,
    Delete,
    // 箭头键
    Up,
    Down,
    Left,
    Right,
    // 标点/符号键
    Minus,
    Equal,
    LeftBracket,
    RightBracket,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    Grave,
}

/// 热键配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HotkeyConfig {
    /// 修饰键列表（至少需要一个）
    pub modifiers: Vec<ModifierKey>,
    /// 常规键（None 表示仅修饰键模式）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<RegularKey>,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        // 默认: Option 键（单修饰键模式）
        Self {
            modifiers: vec![ModifierKey::AltLeft],
            key: None,
        }
    }
}

#[allow(dead_code)]
impl HotkeyConfig {
    /// 创建新的热键配置
    pub fn new(modifiers: Vec<ModifierKey>, key: Option<RegularKey>) -> Self {
        Self { modifiers, key }
    }

    /// 验证配置是否有效（至少需要一个修饰键）
    pub fn is_valid(&self) -> bool {
        !self.modifiers.is_empty()
    }

    /// 获取修饰键集合
    pub fn modifier_set(&self) -> HashSet<ModifierKey> {
        self.modifiers.iter().cloned().collect()
    }

    /// 获取显示字符串（用于 UI 显示）
    pub fn display_string(&self) -> String {
        let mut modifiers = self.modifiers.clone();
        modifiers.sort_by_key(|m| m.sort_key());

        let mut parts: Vec<&str> = modifiers.iter().map(|m| m.display_symbol()).collect();

        if let Some(key) = &self.key {
            parts.push(key.display_symbol());
        }

        parts.join("")
    }
}

#[allow(dead_code)]
impl ModifierKey {
    /// 从 rdev::Key 转换
    pub fn from_rdev_key(key: Key) -> Option<Self> {
        match key {
            Key::MetaLeft => Some(ModifierKey::MetaLeft),
            Key::MetaRight => Some(ModifierKey::MetaRight),
            Key::Alt => Some(ModifierKey::AltLeft),
            Key::AltGr => Some(ModifierKey::AltRight),
            Key::ControlLeft => Some(ModifierKey::ControlLeft),
            Key::ControlRight => Some(ModifierKey::ControlRight),
            Key::ShiftLeft => Some(ModifierKey::ShiftLeft),
            Key::ShiftRight => Some(ModifierKey::ShiftRight),
            Key::Function => Some(ModifierKey::Fn),
            _ => None,
        }
    }

    /// 检查 rdev::Key 是否匹配此修饰键
    pub fn matches_rdev_key(&self, key: Key) -> bool {
        match self {
            ModifierKey::MetaLeft => matches!(key, Key::MetaLeft),
            ModifierKey::MetaRight => matches!(key, Key::MetaRight),
            ModifierKey::AltLeft => matches!(key, Key::Alt),
            ModifierKey::AltRight => matches!(key, Key::AltGr),
            ModifierKey::ControlLeft => matches!(key, Key::ControlLeft),
            ModifierKey::ControlRight => matches!(key, Key::ControlRight),
            ModifierKey::ShiftLeft => matches!(key, Key::ShiftLeft),
            ModifierKey::ShiftRight => matches!(key, Key::ShiftRight),
            ModifierKey::Fn => matches!(key, Key::Function),
        }
    }

    /// 显示符号
    pub fn display_symbol(&self) -> &'static str {
        match self {
            ModifierKey::MetaLeft => "⌘L",
            ModifierKey::MetaRight => "⌘R",
            ModifierKey::AltLeft => "⌥L",
            ModifierKey::AltRight => "⌥R",
            ModifierKey::ControlLeft => "⌃L",
            ModifierKey::ControlRight => "⌃R",
            ModifierKey::ShiftLeft => "⇧L",
            ModifierKey::ShiftRight => "⇧R",
            ModifierKey::Fn => "fn",
        }
    }

    pub fn sort_key(&self) -> u8 {
        match self {
            ModifierKey::Fn => 0,
            ModifierKey::ControlLeft => 10,
            ModifierKey::ControlRight => 11,
            ModifierKey::AltLeft => 20,
            ModifierKey::AltRight => 21,
            ModifierKey::ShiftLeft => 30,
            ModifierKey::ShiftRight => 31,
            ModifierKey::MetaLeft => 40,
            ModifierKey::MetaRight => 41,
        }
    }
}

#[allow(dead_code)]
impl RegularKey {
    /// 从 rdev::Key 转换
    pub fn from_rdev_key(key: Key) -> Option<Self> {
        match key {
            // 字母键
            Key::KeyA => Some(RegularKey::KeyA),
            Key::KeyB => Some(RegularKey::KeyB),
            Key::KeyC => Some(RegularKey::KeyC),
            Key::KeyD => Some(RegularKey::KeyD),
            Key::KeyE => Some(RegularKey::KeyE),
            Key::KeyF => Some(RegularKey::KeyF),
            Key::KeyG => Some(RegularKey::KeyG),
            Key::KeyH => Some(RegularKey::KeyH),
            Key::KeyI => Some(RegularKey::KeyI),
            Key::KeyJ => Some(RegularKey::KeyJ),
            Key::KeyK => Some(RegularKey::KeyK),
            Key::KeyL => Some(RegularKey::KeyL),
            Key::KeyM => Some(RegularKey::KeyM),
            Key::KeyN => Some(RegularKey::KeyN),
            Key::KeyO => Some(RegularKey::KeyO),
            Key::KeyP => Some(RegularKey::KeyP),
            Key::KeyQ => Some(RegularKey::KeyQ),
            Key::KeyR => Some(RegularKey::KeyR),
            Key::KeyS => Some(RegularKey::KeyS),
            Key::KeyT => Some(RegularKey::KeyT),
            Key::KeyU => Some(RegularKey::KeyU),
            Key::KeyV => Some(RegularKey::KeyV),
            Key::KeyW => Some(RegularKey::KeyW),
            Key::KeyX => Some(RegularKey::KeyX),
            Key::KeyY => Some(RegularKey::KeyY),
            Key::KeyZ => Some(RegularKey::KeyZ),
            // 数字键
            Key::Num0 => Some(RegularKey::Num0),
            Key::Num1 => Some(RegularKey::Num1),
            Key::Num2 => Some(RegularKey::Num2),
            Key::Num3 => Some(RegularKey::Num3),
            Key::Num4 => Some(RegularKey::Num4),
            Key::Num5 => Some(RegularKey::Num5),
            Key::Num6 => Some(RegularKey::Num6),
            Key::Num7 => Some(RegularKey::Num7),
            Key::Num8 => Some(RegularKey::Num8),
            Key::Num9 => Some(RegularKey::Num9),
            // 功能键
            Key::F1 => Some(RegularKey::F1),
            Key::F2 => Some(RegularKey::F2),
            Key::F3 => Some(RegularKey::F3),
            Key::F4 => Some(RegularKey::F4),
            Key::F5 => Some(RegularKey::F5),
            Key::F6 => Some(RegularKey::F6),
            Key::F7 => Some(RegularKey::F7),
            Key::F8 => Some(RegularKey::F8),
            Key::F9 => Some(RegularKey::F9),
            Key::F10 => Some(RegularKey::F10),
            Key::F11 => Some(RegularKey::F11),
            Key::F12 => Some(RegularKey::F12),
            // 特殊键
            Key::Space => Some(RegularKey::Space),
            Key::Return => Some(RegularKey::Return),
            Key::Tab => Some(RegularKey::Tab),
            Key::Escape => Some(RegularKey::Escape),
            Key::Backspace => Some(RegularKey::Backspace),
            Key::Delete => Some(RegularKey::Delete),
            // 箭头键
            Key::UpArrow => Some(RegularKey::Up),
            Key::DownArrow => Some(RegularKey::Down),
            Key::LeftArrow => Some(RegularKey::Left),
            Key::RightArrow => Some(RegularKey::Right),
            // 标点/符号键
            Key::Minus => Some(RegularKey::Minus),
            Key::Equal => Some(RegularKey::Equal),
            Key::LeftBracket => Some(RegularKey::LeftBracket),
            Key::RightBracket => Some(RegularKey::RightBracket),
            Key::BackSlash => Some(RegularKey::Backslash),
            Key::SemiColon => Some(RegularKey::Semicolon),
            Key::Quote => Some(RegularKey::Quote),
            Key::Comma => Some(RegularKey::Comma),
            Key::Dot => Some(RegularKey::Period),
            Key::Slash => Some(RegularKey::Slash),
            Key::BackQuote => Some(RegularKey::Grave),
            _ => None,
        }
    }

    /// 转换为 rdev::Key
    pub fn to_rdev_key(&self) -> Key {
        match self {
            // 字母键
            RegularKey::KeyA => Key::KeyA,
            RegularKey::KeyB => Key::KeyB,
            RegularKey::KeyC => Key::KeyC,
            RegularKey::KeyD => Key::KeyD,
            RegularKey::KeyE => Key::KeyE,
            RegularKey::KeyF => Key::KeyF,
            RegularKey::KeyG => Key::KeyG,
            RegularKey::KeyH => Key::KeyH,
            RegularKey::KeyI => Key::KeyI,
            RegularKey::KeyJ => Key::KeyJ,
            RegularKey::KeyK => Key::KeyK,
            RegularKey::KeyL => Key::KeyL,
            RegularKey::KeyM => Key::KeyM,
            RegularKey::KeyN => Key::KeyN,
            RegularKey::KeyO => Key::KeyO,
            RegularKey::KeyP => Key::KeyP,
            RegularKey::KeyQ => Key::KeyQ,
            RegularKey::KeyR => Key::KeyR,
            RegularKey::KeyS => Key::KeyS,
            RegularKey::KeyT => Key::KeyT,
            RegularKey::KeyU => Key::KeyU,
            RegularKey::KeyV => Key::KeyV,
            RegularKey::KeyW => Key::KeyW,
            RegularKey::KeyX => Key::KeyX,
            RegularKey::KeyY => Key::KeyY,
            RegularKey::KeyZ => Key::KeyZ,
            // 数字键
            RegularKey::Num0 => Key::Num0,
            RegularKey::Num1 => Key::Num1,
            RegularKey::Num2 => Key::Num2,
            RegularKey::Num3 => Key::Num3,
            RegularKey::Num4 => Key::Num4,
            RegularKey::Num5 => Key::Num5,
            RegularKey::Num6 => Key::Num6,
            RegularKey::Num7 => Key::Num7,
            RegularKey::Num8 => Key::Num8,
            RegularKey::Num9 => Key::Num9,
            // 功能键
            RegularKey::F1 => Key::F1,
            RegularKey::F2 => Key::F2,
            RegularKey::F3 => Key::F3,
            RegularKey::F4 => Key::F4,
            RegularKey::F5 => Key::F5,
            RegularKey::F6 => Key::F6,
            RegularKey::F7 => Key::F7,
            RegularKey::F8 => Key::F8,
            RegularKey::F9 => Key::F9,
            RegularKey::F10 => Key::F10,
            RegularKey::F11 => Key::F11,
            RegularKey::F12 => Key::F12,
            // 特殊键
            RegularKey::Space => Key::Space,
            RegularKey::Return => Key::Return,
            RegularKey::Tab => Key::Tab,
            RegularKey::Escape => Key::Escape,
            RegularKey::Backspace => Key::Backspace,
            RegularKey::Delete => Key::Delete,
            // 箭头键
            RegularKey::Up => Key::UpArrow,
            RegularKey::Down => Key::DownArrow,
            RegularKey::Left => Key::LeftArrow,
            RegularKey::Right => Key::RightArrow,
            // 标点/符号键
            RegularKey::Minus => Key::Minus,
            RegularKey::Equal => Key::Equal,
            RegularKey::LeftBracket => Key::LeftBracket,
            RegularKey::RightBracket => Key::RightBracket,
            RegularKey::Backslash => Key::BackSlash,
            RegularKey::Semicolon => Key::SemiColon,
            RegularKey::Quote => Key::Quote,
            RegularKey::Comma => Key::Comma,
            RegularKey::Period => Key::Dot,
            RegularKey::Slash => Key::Slash,
            RegularKey::Grave => Key::BackQuote,
        }
    }

    /// 显示符号
    pub fn display_symbol(&self) -> &'static str {
        match self {
            // 字母键
            RegularKey::KeyA => "A",
            RegularKey::KeyB => "B",
            RegularKey::KeyC => "C",
            RegularKey::KeyD => "D",
            RegularKey::KeyE => "E",
            RegularKey::KeyF => "F",
            RegularKey::KeyG => "G",
            RegularKey::KeyH => "H",
            RegularKey::KeyI => "I",
            RegularKey::KeyJ => "J",
            RegularKey::KeyK => "K",
            RegularKey::KeyL => "L",
            RegularKey::KeyM => "M",
            RegularKey::KeyN => "N",
            RegularKey::KeyO => "O",
            RegularKey::KeyP => "P",
            RegularKey::KeyQ => "Q",
            RegularKey::KeyR => "R",
            RegularKey::KeyS => "S",
            RegularKey::KeyT => "T",
            RegularKey::KeyU => "U",
            RegularKey::KeyV => "V",
            RegularKey::KeyW => "W",
            RegularKey::KeyX => "X",
            RegularKey::KeyY => "Y",
            RegularKey::KeyZ => "Z",
            // 数字键
            RegularKey::Num0 => "0",
            RegularKey::Num1 => "1",
            RegularKey::Num2 => "2",
            RegularKey::Num3 => "3",
            RegularKey::Num4 => "4",
            RegularKey::Num5 => "5",
            RegularKey::Num6 => "6",
            RegularKey::Num7 => "7",
            RegularKey::Num8 => "8",
            RegularKey::Num9 => "9",
            // 功能键
            RegularKey::F1 => "F1",
            RegularKey::F2 => "F2",
            RegularKey::F3 => "F3",
            RegularKey::F4 => "F4",
            RegularKey::F5 => "F5",
            RegularKey::F6 => "F6",
            RegularKey::F7 => "F7",
            RegularKey::F8 => "F8",
            RegularKey::F9 => "F9",
            RegularKey::F10 => "F10",
            RegularKey::F11 => "F11",
            RegularKey::F12 => "F12",
            // 特殊键
            RegularKey::Space => "␣",
            RegularKey::Return => "↵",
            RegularKey::Tab => "⇥",
            RegularKey::Escape => "⎋",
            RegularKey::Backspace => "⌫",
            RegularKey::Delete => "⌦",
            // 箭头键
            RegularKey::Up => "↑",
            RegularKey::Down => "↓",
            RegularKey::Left => "←",
            RegularKey::Right => "→",
            // 标点/符号键
            RegularKey::Minus => "-",
            RegularKey::Equal => "=",
            RegularKey::LeftBracket => "[",
            RegularKey::RightBracket => "]",
            RegularKey::Backslash => "\\",
            RegularKey::Semicolon => ";",
            RegularKey::Quote => "'",
            RegularKey::Comma => ",",
            RegularKey::Period => ".",
            RegularKey::Slash => "/",
            RegularKey::Grave => "`",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = HotkeyConfig::default();
        assert_eq!(config.modifiers, vec![ModifierKey::AltLeft]);
        assert_eq!(config.key, None);
        assert!(config.is_valid());
    }

    #[test]
    fn test_display_string() {
        let config = HotkeyConfig {
            modifiers: vec![ModifierKey::MetaRight, ModifierKey::ShiftLeft],
            key: Some(RegularKey::Space),
        };
        assert_eq!(config.display_string(), "⇧L⌘R␣");
    }

    #[test]
    fn test_modifier_from_rdev() {
        assert_eq!(
            ModifierKey::from_rdev_key(Key::MetaLeft),
            Some(ModifierKey::MetaLeft)
        );
        assert_eq!(ModifierKey::from_rdev_key(Key::Alt), Some(ModifierKey::AltLeft));
        assert_eq!(ModifierKey::from_rdev_key(Key::AltGr), Some(ModifierKey::AltRight));
        assert_eq!(ModifierKey::from_rdev_key(Key::Space), None);
    }

    #[test]
    fn test_regular_key_from_rdev() {
        assert_eq!(
            RegularKey::from_rdev_key(Key::Space),
            Some(RegularKey::Space)
        );
        assert_eq!(RegularKey::from_rdev_key(Key::KeyA), Some(RegularKey::KeyA));
        assert_eq!(RegularKey::from_rdev_key(Key::Alt), None);
    }
}
