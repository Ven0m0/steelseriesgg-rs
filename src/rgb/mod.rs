//! RGB lighting control and effects.

use crate::devices::key_mapping::{KeyId, KeyMapping, tkl_key_position};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// RGB color representation.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Create a new color from RGB values.
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Create color from hex value (0xRRGGBB).
    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
        }
    }

    /// Convert to hex value.
    pub const fn to_hex(&self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }

    /// Parse a colour name (`red`, `off`, ...) or a `RRGGBB` / `#RRGGBB` hex string.
    ///
    /// Names take the CSS values, except `green`, which stays full-brightness `#00FF00`
    /// (CSS `lime`) so it reads as green on an LED instead of the dark CSS `#008000`.
    pub fn parse(s: &str) -> Option<Color> {
        const NAMED: [(&str, Color); 12] = [
            ("red", Color::RED),
            ("green", Color::GREEN),
            ("blue", Color::BLUE),
            ("white", Color::WHITE),
            ("black", Color::BLACK),
            ("off", Color::BLACK),
            ("cyan", Color::CYAN),
            ("magenta", Color::MAGENTA),
            ("yellow", Color::YELLOW),
            ("orange", Color::ORANGE),
            ("purple", Color::PURPLE),
            ("pink", Color::PINK),
        ];
        if let Some((_, color)) = NAMED.iter().find(|(name, _)| s.eq_ignore_ascii_case(name)) {
            return Some(*color);
        }

        let hex = s.trim_start_matches('#');
        if hex.len() == 6
            && let Ok(val) = u32::from_str_radix(hex, 16)
        {
            return Some(Color::from_hex(val));
        }

        None
    }

    /// Black (off).
    pub const BLACK: Color = Color::new(0, 0, 0);
    /// White.
    pub const WHITE: Color = Color::new(255, 255, 255);
    /// Red.
    pub const RED: Color = Color::new(255, 0, 0);
    /// Green.
    pub const GREEN: Color = Color::new(0, 255, 0);
    /// Blue.
    pub const BLUE: Color = Color::new(0, 0, 255);
    /// Cyan.
    pub const CYAN: Color = Color::new(0, 255, 255);
    /// Magenta.
    pub const MAGENTA: Color = Color::new(255, 0, 255);
    /// Yellow.
    pub const YELLOW: Color = Color::new(255, 255, 0);
    /// Orange (CSS `orange`, `#FFA500`).
    pub const ORANGE: Color = Color::new(255, 165, 0);
    /// Purple (CSS `purple`, `#800080`).
    pub const PURPLE: Color = Color::new(128, 0, 128);
    /// Pink (CSS `pink`, `#FFC0CB`).
    pub const PINK: Color = Color::new(255, 192, 203);

    /// Default 7-color sequence for wave effects.
    pub const DEFAULT_COLORS: [Color; 7] = [
        Color::RED,
        Color::ORANGE,
        Color::YELLOW,
        Color::GREEN,
        Color::CYAN,
        Color::BLUE,
        Color::PURPLE,
    ];

    /// Standard 8-color rainbow sequence.
    pub const RAINBOW_COLORS: [Color; 8] = [
        Color::RED,
        Color::ORANGE,
        Color::YELLOW,
        Color::GREEN,
        Color::CYAN,
        Color::BLUE,
        Color::PURPLE,
        Color::MAGENTA,
    ];

    /// Blend between two colors.
    #[inline]
    pub fn blend(a: Color, b: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let inv_t = 1.0 - t; // Pre-calculate inverse

        // Use more efficient blending with fewer operations
        Color {
            r: (a.r as f32 * inv_t + b.r as f32 * t) as u8,
            g: (a.g as f32 * inv_t + b.g as f32 * t) as u8,
            b: (a.b as f32 * inv_t + b.b as f32 * t) as u8,
        }
    }

    /// Scale brightness (0.0 = black, 1.0 = original).
    #[inline]
    pub fn scale(&self, factor: f32) -> Color {
        let factor = factor.clamp(0.0, 1.0);
        Color {
            r: (self.r as f32 * factor) as u8,
            g: (self.g as f32 * factor) as u8,
            b: (self.b as f32 * factor) as u8,
        }
    }

    /// Convert from HSV to RGB.
    /// Optimized version with reduced branching and fewer operations.
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Color {
        let h = h % 360.0;
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let c = v * s;
        let h_sector = h / 60.0;
        let x = c * (1.0 - (h_sector % 2.0 - 1.0).abs());
        let m = v - c;

        // Use integer sector for faster branching
        let sector = h_sector as i32;
        let (r, g, b) = match sector {
            0 => (c, x, 0.0), // 0-60
            1 => (x, c, 0.0), // 60-120
            2 => (0.0, c, x), // 120-180
            3 => (0.0, x, c), // 180-240
            4 => (x, 0.0, c), // 240-300
            _ => (c, 0.0, x), // 300-360
        };

        // Single multiplication by 255.0 instead of per-component
        let scale = 255.0;
        Color {
            r: ((r + m) * scale) as u8,
            g: ((g + m) * scale) as u8,
            b: ((b + m) * scale) as u8,
        }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// RGB lighting effect types.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub enum Effect {
    /// Static single color.
    Static { color: Color },

    /// Breathing effect (pulse).
    Breathing {
        color: Color,
        speed: f32, // Cycles per second
    },

    /// Color cycle through spectrum.
    Spectrum {
        speed: f32, // Cycles per second
    },

    /// Wave effect across zones.
    Wave {
        colors: Vec<Color>,
        speed: f32,
        direction: WaveDirection,
    },

    /// Reactive effect (responds to key presses).
    Reactive {
        color: Color,
        duration: f32, // Seconds
    },

    /// Gradient between two colors.
    Gradient { start: Color, end: Color },

    /// Custom per-zone colors.
    Custom { colors: Vec<Color> },

    /// Disabled (all LEDs off).
    Off,

    /// The per-key frame in `direct-frame-<pid>.bin`, the last frame ssgg sent a direct-mode keyboard. The daemon
    /// resends that file; the effect maths render it black, as a fallback only.
    SavedFrame,
}

/// Wave effect direction.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum WaveDirection {
    LeftToRight,
    RightToLeft,
    CenterOut,
    OutCenter,
}

impl Default for Effect {
    fn default() -> Self {
        Effect::Static { color: Color::WHITE }
    }
}

/// Per-key RGB lighting effect types.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum PerKeyEffect {
    /// Static single color for all keys.
    Static { color: Color },

    /// Per-key breathing effect.
    Breathing {
        color: Color,
        speed: f32, // Cycles per second
    },

    /// Color cycle through spectrum (all keys synchronized).
    Spectrum {
        speed: f32, // Cycles per second
    },

    /// Wave effect across keyboard rows/columns.
    Wave {
        colors: Vec<Color>,
        speed: f32,
        direction: KeyWaveDirection,
    },

    /// Ripple effect from center or specific keys.
    Ripple {
        color: Color,
        speed: f32,
        center_keys: Vec<KeyId>, // Keys to start ripple from
    },

    /// Reactive effect (responds to specific key presses).
    Reactive {
        base_color: Color,
        highlight_color: Color,
        duration: f32,           // Seconds
        active_keys: Vec<KeyId>, // Currently highlighted keys
    },

    /// Gradient across keyboard layout.
    Gradient {
        start: Color,
        end: Color,
        direction: GradientDirection,
    },

    /// Custom per-key colors.
    Custom { key_colors: HashMap<KeyId, Color> },

    /// Gaming-specific zones (WASD, arrow keys, etc.).
    GameZone {
        wasd_color: Color,
        arrow_keys_color: Color,
        function_keys_color: Color,
        number_row_color: Color,
        default_color: Color,
    },

    /// Disabled (all keys off).
    Off,
}

/// Wave direction for per-key effects.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum KeyWaveDirection {
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
    CenterOut,
    OutCenter,
    Diagonal,
}

/// Gradient direction for per-key effects.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum GradientDirection {
    Horizontal, // Left to right
    Vertical,   // Top to bottom
    Diagonal,   // Top-left to bottom-right
    Radial,     // Center outward
}

/// Color blending mode for row/column effects.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum BlendMode {
    Add,      // Add colors together (clamped)
    Multiply, // Multiply colors
    Average,  // Average the colors
    Overlay,  // Row color overlays column
}

impl Default for PerKeyEffect {
    fn default() -> Self {
        PerKeyEffect::Static { color: Color::WHITE }
    }
}

/// Timing mode for effect rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TimingMode {
    /// Fixed timing interval (legacy mode)
    Fixed,
    /// Adaptive timing based on effect complexity and system performance
    #[default]
    Adaptive,
    /// High performance mode with optimizations for consistent timing
    HighPerformance,
}

/// RGB effect engine that computes colors over time with adaptive timing support.
pub struct EffectEngine {
    effect: Effect,
    start_time: Instant,
    zone_count: usize,
    /// Cached colors from last computation
    cached_colors: Vec<Color>,
    /// Last time colors were computed
    last_compute_time: Duration,
    /// Timing mode for adaptive performance
    timing_mode: TimingMode,
    /// Dynamic cache threshold based on effect complexity
    cache_threshold: Duration,
    /// Base cache threshold (16ms = ~60 FPS)
    base_cache_threshold: Duration,
}

impl EffectEngine {
    /// Create a new effect engine with default adaptive timing.
    pub fn new(effect: Effect, zone_count: usize) -> Self {
        let mut engine = Self {
            effect,
            start_time: Instant::now(),
            zone_count,
            cached_colors: Vec::with_capacity(zone_count),
            last_compute_time: Duration::ZERO,
            timing_mode: TimingMode::default(),
            cache_threshold: Duration::from_millis(16), // Base threshold
            base_cache_threshold: Duration::from_millis(16),
        };

        // Calculate initial frame budget based on effect complexity
        engine.update_cache_threshold();
        engine
    }

    /// Create a new effect engine with specific timing mode.
    pub fn with_timing_mode(effect: Effect, zone_count: usize, timing_mode: TimingMode) -> Self {
        let mut engine = Self {
            effect,
            start_time: Instant::now(),
            zone_count,
            cached_colors: vec![Color::BLACK; zone_count],
            last_compute_time: Duration::ZERO,
            timing_mode,
            cache_threshold: Duration::from_millis(16),
            base_cache_threshold: Duration::from_millis(16),
        };

        engine.update_cache_threshold();
        engine
    }

    /// Set a new effect and update timing accordingly.
    pub fn set_effect(&mut self, effect: Effect) {
        self.effect = effect;
        self.start_time = Instant::now();
        self.last_compute_time = Duration::ZERO; // Force recompute on next call
        self.update_cache_threshold(); // Recalculate timing based on new effect
    }

    /// Set the timing mode.
    pub fn set_timing_mode(&mut self, mode: TimingMode) {
        self.timing_mode = mode;
        self.update_cache_threshold();
    }

    /// Get the current timing mode.
    pub fn timing_mode(&self) -> TimingMode {
        self.timing_mode
    }

    /// Calculate frame budget based on effect complexity and timing mode.
    pub fn calculate_frame_budget(&self) -> Duration {
        match self.timing_mode {
            TimingMode::Fixed => self.base_cache_threshold,
            TimingMode::Adaptive => {
                let complexity = self.calculate_effect_complexity();
                match complexity {
                    crate::performance::EffectComplexity::Simple => Duration::from_millis(33), // 30 FPS
                    crate::performance::EffectComplexity::Medium => Duration::from_millis(16), // 60 FPS
                    crate::performance::EffectComplexity::High => Duration::from_millis(8),    // 120 FPS
                    crate::performance::EffectComplexity::Critical => Duration::from_millis(4), // 240 FPS
                }
            }
            TimingMode::HighPerformance => {
                // Aggressive timing for consistent performance
                let complexity = self.calculate_effect_complexity();
                match complexity {
                    crate::performance::EffectComplexity::Simple => Duration::from_millis(12), // 83 FPS
                    crate::performance::EffectComplexity::Medium => Duration::from_millis(8),  // 120 FPS
                    crate::performance::EffectComplexity::High => Duration::from_millis(4),    // 240 FPS
                    crate::performance::EffectComplexity::Critical => Duration::from_millis(2), // 500 FPS
                }
            }
        }
    }

    /// Calculate effect complexity for the current effect.
    fn calculate_effect_complexity(&self) -> crate::performance::EffectComplexity {
        crate::performance::calculate_effect_complexity(&self.effect)
    }

    /// Update cache threshold based on current effect and timing mode.
    fn update_cache_threshold(&mut self) {
        self.cache_threshold = self.calculate_frame_budget();
    }

    /// Get the current effect.
    pub fn effect(&self) -> &Effect {
        &self.effect
    }

    /// Compute current colors for all zones.
    /// Uses caching to avoid unnecessary recomputation.
    #[inline]
    pub fn compute(&mut self) -> &[Color] {
        let elapsed = self.start_time.elapsed();

        // Return cached colors if delta is below threshold (but always compute on first call)
        if self.last_compute_time != Duration::ZERO
            && elapsed.saturating_sub(self.last_compute_time) < self.cache_threshold
        {
            return &self.cached_colors;
        }

        let elapsed_secs = elapsed.as_secs_f32();

        // Reuse cached vector to avoid allocations - use truncate instead of clear + resize
        self.cached_colors.clear();

        match &self.effect {
            Effect::Static { color } => {
                // Use extend with repeat iterator for better performance than resize
                self.cached_colors.extend(std::iter::repeat_n(*color, self.zone_count));
            }

            Effect::Breathing { color, speed } => {
                // Sine wave for breathing effect - use optimized sin approximation for better performance
                let t = (elapsed_secs * speed * 2.0 * std::f32::consts::PI).sin();
                let brightness = (t + 1.0) * 0.5; // Use multiplication instead of division
                let scaled_color = color.scale(brightness);
                self.cached_colors
                    .extend(std::iter::repeat_n(scaled_color, self.zone_count));
            }

            Effect::Spectrum { speed } => {
                // Cycle through hue
                let hue = (elapsed_secs * speed * 360.0) % 360.0;
                let color = Color::from_hsv(hue, 1.0, 1.0);
                self.cached_colors.extend(std::iter::repeat_n(color, self.zone_count));
            }

            Effect::Wave {
                colors,
                speed,
                direction,
            } => {
                if colors.is_empty() {
                    self.cached_colors
                        .extend(std::iter::repeat_n(Color::BLACK, self.zone_count));
                } else {
                    let phase = elapsed_secs * speed;
                    let zone_count_f32 = self.zone_count as f32;
                    let center = zone_count_f32 * 0.5; // Pre-calculate center

                    // Pre-allocate capacity to avoid reallocations
                    self.cached_colors.reserve(self.zone_count);

                    for i in 0..self.zone_count {
                        let i_f32 = i as f32;
                        let zone_offset = match direction {
                            WaveDirection::LeftToRight => i_f32 / zone_count_f32,
                            WaveDirection::RightToLeft => 1.0 - (i_f32 / zone_count_f32),
                            WaveDirection::CenterOut => (i_f32 - center).abs() / center,
                            WaveDirection::OutCenter => 1.0 - (i_f32 - center).abs() / center,
                        };

                        self.cached_colors.push(wave_color(colors, phase + zone_offset));
                    }
                }
            }

            Effect::Reactive { color, .. } => {
                // Base state - actual reactivity handled by input events
                let scaled_color = color.scale(0.2);
                self.cached_colors
                    .extend(std::iter::repeat_n(scaled_color, self.zone_count));
            }

            Effect::Gradient { start, end } => {
                // Pre-allocate capacity and calculate division once
                self.cached_colors.reserve(self.zone_count);
                let divisor = self.zone_count.saturating_sub(1).max(1) as f32;

                for i in 0..self.zone_count {
                    let t = i as f32 / divisor;
                    self.cached_colors.push(Color::blend(*start, *end, t));
                }
            }

            Effect::Custom { colors } => {
                let copy_len = colors.len().min(self.zone_count);
                self.cached_colors.extend_from_slice(&colors[..copy_len]);
                if self.zone_count > copy_len {
                    let remaining = self.zone_count - copy_len;
                    self.cached_colors.extend(std::iter::repeat_n(Color::BLACK, remaining));
                }
            }

            Effect::Off | Effect::SavedFrame => {
                self.cached_colors
                    .extend(std::iter::repeat_n(Color::BLACK, self.zone_count));
            }
        }

        // Update last compute time
        self.last_compute_time = elapsed;

        &self.cached_colors
    }

    /// Reset the effect timer.
    pub fn reset(&mut self) {
        self.start_time = Instant::now();
    }

    /// [EXPERIMENTAL] Colour of each key in `keys` (HID usages) for the current effect, for keyboards lit by one
    /// direct frame per tick: the zone math with each key's [`tkl_key_position`] as its offset, so a wave sweeps
    /// across the board instead of collapsing to one colour. A key the grid does not hold sits at the centre.
    pub fn compute_keys(&self, keys: &[u8]) -> Vec<(u8, Color)> {
        let elapsed_secs = self.start_time.elapsed().as_secs_f32();
        keys.iter()
            .map(|&usage| {
                let (x, y) = tkl_key_position(usage).unwrap_or((0.5, 0.5));
                (usage, self.key_color(elapsed_secs, x, y))
            })
            .collect()
    }

    fn key_color(&self, elapsed_secs: f32, x: f32, y: f32) -> Color {
        match &self.effect {
            Effect::Static { color } => *color,
            Effect::Breathing { color, speed } => {
                color.scale(((elapsed_secs * speed * 2.0 * std::f32::consts::PI).sin() + 1.0) * 0.5)
            }
            Effect::Spectrum { speed } => Color::from_hsv((elapsed_secs * speed * 360.0) % 360.0, 1.0, 1.0),
            Effect::Wave { colors, .. } if colors.is_empty() => Color::BLACK,
            Effect::Wave {
                colors,
                speed,
                direction,
            } => {
                // Distance from the centre, 1.0 at a corner.
                let radius = ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() / std::f32::consts::FRAC_1_SQRT_2;
                let offset = match direction {
                    WaveDirection::LeftToRight => x,
                    WaveDirection::RightToLeft => 1.0 - x,
                    WaveDirection::CenterOut => radius,
                    WaveDirection::OutCenter => 1.0 - radius,
                };
                wave_color(colors, elapsed_secs * speed + offset)
            }
            Effect::Reactive { color, .. } => color.scale(0.2),
            Effect::Gradient { start, end } => Color::blend(*start, *end, x),
            // Zones spread across the board left to right.
            Effect::Custom { colors } => colors
                .get(((x * colors.len() as f32) as usize).min(colors.len().saturating_sub(1)))
                .copied()
                .unwrap_or(Color::BLACK),
            Effect::Off | Effect::SavedFrame => Color::BLACK,
        }
    }
}

/// Time between two direct frames of an animation: 25 fps (GG streams about 19 fps to the wired Apex Pro TKL 2023).
/// Streaming at 25 fps is confirmed on `0x1628` (2026-11-10); Linux untested.
pub const DIRECT_FRAME_INTERVAL: Duration = Duration::from_millis(40);

/// Colour at wave position `t` (wraps at 1.0) of a non-empty colour cycle, blended between neighbours.
fn wave_color(colors: &[Color], t: f32) -> Color {
    let color_pos = (t % 1.0) * colors.len() as f32;
    let color_index = color_pos as usize % colors.len();
    let next_index = (color_index + 1) % colors.len();
    Color::blend(colors[color_index], colors[next_index], color_pos % 1.0)
}

/// Per-key RGB effect engine that computes colors for individual keys.
pub struct PerKeyEffectEngine {
    effect: PerKeyEffect,
    start_time: Instant,
    key_mapping: KeyMapping,
    /// Cached colors from last computation
    cached_key_colors: HashMap<KeyId, Color>,
    /// Last time colors were computed
    last_compute_time: Duration,
    /// Minimum time between recomputes (16ms = ~60 FPS)
    cache_threshold: Duration,
    /// Reactive effect state
    reactive_state: HashMap<KeyId, f32>, // Key -> time remaining
}

impl PerKeyEffectEngine {
    /// Get the current cached colors map.
    pub fn get_cached_colors(&self) -> &HashMap<KeyId, Color> {
        &self.cached_key_colors
    }

    /// Create a new per-key effect engine.
    pub fn new(effect: PerKeyEffect, key_mapping: KeyMapping) -> Self {
        Self {
            effect,
            start_time: Instant::now(),
            key_mapping,
            cached_key_colors: HashMap::with_capacity(128),
            last_compute_time: Duration::ZERO,
            cache_threshold: Duration::from_millis(16), // ~60 FPS
            reactive_state: HashMap::with_capacity(32),
        }
    }

    /// Set a new effect.
    pub fn set_effect(&mut self, effect: PerKeyEffect) {
        self.effect = effect;
        self.start_time = Instant::now();
        self.last_compute_time = Duration::ZERO; // Force recompute on next call
    }

    /// Get the current effect.
    pub fn effect(&self) -> &PerKeyEffect {
        &self.effect
    }

    /// Trigger reactive effect for specific keys.
    pub fn trigger_reactive(&mut self, keys: &[KeyId], duration: f32) {
        for &key in keys {
            self.reactive_state.insert(key, duration);
        }
    }

    /// Update reactive effect state.
    fn update_reactive_state(&mut self, delta_time: f32) {
        self.reactive_state.retain(|_, time_remaining| {
            *time_remaining -= delta_time;
            *time_remaining > 0.0
        });
    }

    /// Static helper to get keyboard center without borrowing self
    fn get_keyboard_center_static() -> (f32, f32) {
        (0.5, 0.5) // Center of normalized coordinate space
    }

    /// Static helper to get key position from HID code.
    /// Returns normalized coordinates (0.0-1.0) based on HID code.
    fn get_key_position_static(hid_code: u8) -> (f32, f32) {
        // Map HID code to approximate keyboard position
        let row = match hid_code {
            0x04..=0x1D => 0, // A-Z keys (top letter row)
            0x1E..=0x27 => 1, // Number row
            0x28..=0x2F => 2, // Enter, shift row
            0x30..=0x35 => 3, // Bottom row (space, etc.)
            0x36..=0x3F => 4, // Function keys area
            _ => 2,           // Default to middle
        };
        let col = (hid_code % 10) as f32 / 10.0;
        (col, row as f32 / 5.0)
    }

    /// Static helper to calculate distance between two keys by their HID codes.
    fn key_distance_static(hid1: u8, hid2: u8) -> f32 {
        let (x1, y1) = Self::get_key_position_static(hid1);
        let (x2, y2) = Self::get_key_position_static(hid2);
        ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt()
    }

    /// Compute colors for all keys.
    #[inline]
    pub fn compute(&mut self) -> &HashMap<KeyId, Color> {
        let elapsed = self.start_time.elapsed();

        // Return cached colors if delta is below threshold (but always compute on first call)
        if self.last_compute_time != Duration::ZERO
            && elapsed.saturating_sub(self.last_compute_time) < self.cache_threshold
        {
            return &self.cached_key_colors;
        }

        let elapsed_secs = elapsed.as_secs_f32();
        let delta_time = if self.last_compute_time == Duration::ZERO {
            0.0
        } else {
            elapsed.saturating_sub(self.last_compute_time).as_secs_f32()
        };

        // Update reactive state
        self.update_reactive_state(delta_time);

        // Optimization: Handle both population (first run) and updates (subsequent runs)
        // cleanly without clearing the map or duplicating logic.
        if self.cached_key_colors.is_empty() {
            // First run: Iterate all keys from mapping and populate
            let keys = self.key_mapping.get_all_keys();
            let mut new_colors = HashMap::with_capacity(keys.len());

            if let PerKeyEffect::Static { color } = self.effect {
                for key in keys {
                    new_colors.insert(*key, color);
                }
            } else {
                for key in keys {
                    let mut color = Color::BLACK;
                    Self::apply_effect_static(
                        &self.effect,
                        *key,
                        &mut color,
                        &self.key_mapping,
                        &self.reactive_state,
                        elapsed_secs,
                    );
                    new_colors.insert(*key, color);
                }
            }
            self.cached_key_colors = new_colors;
        } else {
            // Fast path: Update existing entries in place
            // NOTE: This assumes the key set doesn't change, which is true for a fixed keyboard layout
            for (key, color) in self.cached_key_colors.iter_mut() {
                Self::apply_effect_static(
                    &self.effect,
                    *key,
                    color,
                    &self.key_mapping,
                    &self.reactive_state,
                    elapsed_secs,
                );
            }
        }

        // Update last compute time
        self.last_compute_time = elapsed;

        &self.cached_key_colors
    }

    /// Static helper to apply effect to a single key.
    /// Used by both initial population and update loops to avoid code duplication.
    fn apply_effect_static(
        effect: &PerKeyEffect,
        key: KeyId,
        color: &mut Color,
        key_mapping: &KeyMapping,
        reactive_state: &HashMap<KeyId, f32>,
        elapsed_secs: f32,
    ) {
        match effect {
            PerKeyEffect::Static { color: c } => *color = *c,

            PerKeyEffect::Breathing { color: c, speed } => {
                let t = (elapsed_secs * speed * 2.0 * std::f32::consts::PI).sin();
                let brightness = (t + 1.0) * 0.5;
                *color = c.scale(brightness);
            }

            PerKeyEffect::Spectrum { speed } => {
                let hue = (elapsed_secs * speed * 360.0) % 360.0;
                *color = Color::from_hsv(hue, 1.0, 1.0);
            }

            PerKeyEffect::Wave {
                colors,
                speed,
                direction,
            } => {
                if colors.is_empty() {
                    *color = Color::BLACK;
                } else if let Some(address) = key_mapping.get_key_address(key) {
                    let (x, y) = Self::get_key_position_static(address.hid_code);
                    let wave_pos = match direction {
                        KeyWaveDirection::LeftToRight => x,
                        KeyWaveDirection::RightToLeft => 1.0 - x,
                        KeyWaveDirection::TopToBottom => y,
                        KeyWaveDirection::BottomToTop => 1.0 - y,
                        KeyWaveDirection::Diagonal => (x + y) * 0.5,
                        KeyWaveDirection::CenterOut => {
                            let (cx, cy) = Self::get_keyboard_center_static();
                            ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
                        }
                        KeyWaveDirection::OutCenter => {
                            let (cx, cy) = Self::get_keyboard_center_static();
                            1.0 - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt()
                        }
                    };

                    let phase = elapsed_secs * speed;
                    let t = (phase + wave_pos) % 1.0;
                    let color_pos = t * colors.len() as f32;
                    let color_index = color_pos as usize % colors.len();
                    let next_index = (color_index + 1) % colors.len();
                    let blend_t = color_pos % 1.0;

                    *color = Color::blend(colors[color_index], colors[next_index], blend_t);
                } else {
                    *color = Color::BLACK;
                }
            }

            PerKeyEffect::Ripple {
                color: c,
                speed,
                center_keys,
            } => {
                if center_keys.is_empty() {
                    if let Some(address) = key_mapping.get_key_address(key) {
                        let (x, y) = Self::get_key_position_static(address.hid_code);
                        let (cx, cy) = Self::get_keyboard_center_static();
                        let distance = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                        let ripple_pos = (elapsed_secs * speed - distance * 3.0).rem_euclid(2.0);
                        let brightness = if ripple_pos > 0.0 && ripple_pos < 1.0 {
                            (ripple_pos * std::f32::consts::PI).sin()
                        } else {
                            0.0
                        };
                        *color = c.scale(brightness);
                    } else {
                        *color = Color::BLACK;
                    }
                } else {
                    let mut max_brightness = 0.0f32;
                    let key_hid = key_mapping.get_key_address(key).map(|a| a.hid_code).unwrap_or(0);
                    for &center_key in center_keys {
                        let center_hid = key_mapping.get_key_address(center_key).map(|a| a.hid_code).unwrap_or(0);
                        let distance = Self::key_distance_static(key_hid, center_hid);
                        if distance != f32::INFINITY {
                            let ripple_pos = (elapsed_secs * speed - distance * 5.0).rem_euclid(2.0);
                            let brightness = if ripple_pos > 0.0 && ripple_pos < 1.0 {
                                (ripple_pos * std::f32::consts::PI).sin()
                            } else {
                                0.0
                            };
                            max_brightness = max_brightness.max(brightness);
                        }
                    }
                    *color = c.scale(max_brightness);
                }
            }

            PerKeyEffect::Reactive {
                base_color,
                highlight_color,
                duration: _,
                active_keys,
            } => {
                *color = if active_keys.contains(&key) || reactive_state.contains_key(&key) {
                    *highlight_color
                } else {
                    *base_color
                };
            }

            PerKeyEffect::Gradient { start, end, direction } => {
                if let Some(address) = key_mapping.get_key_address(key) {
                    let (x, y) = Self::get_key_position_static(address.hid_code);
                    let t = match direction {
                        GradientDirection::Horizontal => x,
                        GradientDirection::Vertical => y,
                        GradientDirection::Diagonal => (x + y) * 0.5,
                        GradientDirection::Radial => {
                            let (cx, cy) = Self::get_keyboard_center_static();
                            ((x - cx).powi(2) + (y - cy).powi(2)).sqrt().min(1.0)
                        }
                    };
                    *color = Color::blend(*start, *end, t);
                } else {
                    *color = Color::BLACK;
                }
            }

            PerKeyEffect::Custom { key_colors } => {
                *color = key_colors.get(&key).copied().unwrap_or(Color::BLACK);
            }

            PerKeyEffect::GameZone {
                wasd_color,
                arrow_keys_color,
                function_keys_color,
                number_row_color,
                default_color,
            } => {
                *color = match key {
                    // WASD cluster
                    KeyId::W | KeyId::A | KeyId::S | KeyId::D => *wasd_color,

                    // Arrow keys
                    KeyId::ArrowUp | KeyId::ArrowDown | KeyId::ArrowLeft | KeyId::ArrowRight => *arrow_keys_color,

                    // Function keys
                    KeyId::F1
                    | KeyId::F2
                    | KeyId::F3
                    | KeyId::F4
                    | KeyId::F5
                    | KeyId::F6
                    | KeyId::F7
                    | KeyId::F8
                    | KeyId::F9
                    | KeyId::F10
                    | KeyId::F11
                    | KeyId::F12 => *function_keys_color,

                    // Number row
                    KeyId::Key1
                    | KeyId::Key2
                    | KeyId::Key3
                    | KeyId::Key4
                    | KeyId::Key5
                    | KeyId::Key6
                    | KeyId::Key7
                    | KeyId::Key8
                    | KeyId::Key9
                    | KeyId::Key0 => *number_row_color,

                    // Default for all other keys
                    _ => *default_color,
                };
            }

            PerKeyEffect::Off => {
                *color = Color::BLACK;
            }
        }
    }

    /// Reset the effect timer.
    pub fn reset(&mut self) {
        self.start_time = Instant::now();
    }

    /// Get current colors as a vector of (KeyId, Color) pairs.
    pub fn get_key_colors(&mut self) -> Vec<(KeyId, Color)> {
        let colors = self.compute();
        colors.iter().map(|(&key, &color)| (key, color)).collect()
    }

    /// Get color for a specific key.
    pub fn get_key_color(&mut self, key: KeyId) -> Color {
        let colors = self.compute();
        colors.get(&key).copied().unwrap_or(Color::BLACK)
    }
}

/// RGB controller for managing device lighting.
pub struct RgbController {
    engine: EffectEngine,
    brightness: f32,
    scaled_colors: Vec<Color>,
}

/// Per-key RGB controller for managing individual key lighting.
pub struct PerKeyRgbController {
    engine: PerKeyEffectEngine,
    brightness: f32,
    performance_manager: Option<crate::performance::PerformanceManager>,
    /// Buffer for scaled colors to avoid reallocations
    scaled_key_colors: Vec<(KeyId, Color)>,
}

impl PerKeyRgbController {
    /// Create a new per-key RGB controller.
    pub fn new(key_mapping: KeyMapping) -> Self {
        let key_count = key_mapping.get_all_keys().len();
        Self {
            engine: PerKeyEffectEngine::new(PerKeyEffect::default(), key_mapping),
            brightness: 1.0,
            performance_manager: None,
            scaled_key_colors: Vec::with_capacity(key_count),
        }
    }

    /// Create a new per-key RGB controller with performance optimization enabled.
    pub fn new_with_performance(key_mapping: KeyMapping) -> Self {
        let key_count = key_mapping.get_all_keys().len();
        Self {
            engine: PerKeyEffectEngine::new(PerKeyEffect::default(), key_mapping),
            brightness: 1.0,
            performance_manager: Some(crate::performance::PerformanceManager::new()),
            scaled_key_colors: Vec::with_capacity(key_count),
        }
    }

    /// Enable performance optimizations.
    pub fn enable_performance_optimization(&mut self) {
        if self.performance_manager.is_none() {
            self.performance_manager = Some(crate::performance::PerformanceManager::new());
        }
    }

    /// Disable performance optimizations.
    pub fn disable_performance_optimization(&mut self) {
        self.performance_manager = None;
    }

    /// Set the lighting effect.
    pub fn set_effect(&mut self, effect: PerKeyEffect) {
        self.engine.set_effect(effect);
    }

    /// Set brightness (0.0 to 1.0).
    pub fn set_brightness(&mut self, brightness: f32) {
        self.brightness = brightness.clamp(0.0, 1.0);
    }

    /// Get current brightness.
    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    /// Trigger reactive effect for specific keys.
    pub fn trigger_reactive(&mut self, keys: &[KeyId], duration: f32) {
        self.engine.trigger_reactive(keys, duration);
    }

    /// Compute current colors for all keys with brightness applied.
    #[inline]
    pub fn compute_key_colors(&mut self) -> &[(KeyId, Color)] {
        let start_time = std::time::Instant::now();

        // Split borrows to avoid cloning the HashMap
        let engine = &mut self.engine;
        let perf_mgr_opt = &mut self.performance_manager;
        let scaled_colors = &mut self.scaled_key_colors;
        let brightness = self.brightness;

        // Reset buffer
        scaled_colors.clear();

        // Helper to apply brightness
        let apply_brightness = |color: Color, b: f32| -> Color {
            if (b - 1.0).abs() < f32::EPSILON {
                color
            } else {
                color.scale(b)
            }
        };

        if let Some(perf_mgr) = perf_mgr_opt {
            let elapsed = engine.start_time.elapsed();
            // Get key count without holding a borrow to keys slice
            let key_count = engine.key_mapping.total_keys;

            // Try cache first
            if let Some(cached_colors) = perf_mgr.get_cached_effect(engine.effect(), elapsed, key_count) {
                // Cache hit - populate directly from cache
                // keys and cached_colors should correspond 1:1 if cached_keys is stable
                let keys = engine.key_mapping.get_all_keys();
                for (i, &key) in keys.iter().enumerate() {
                    if i < cached_colors.len() {
                        let color = cached_colors[i];
                        scaled_colors.push((key, apply_brightness(color, brightness)));
                    }
                }
            } else {
                // Cache miss - compute and cache

                // 1. Force computation/update of internal cache
                // We ignore the return value to drop the mutable borrow immediately
                engine.compute();

                let computation_time = start_time.elapsed();

                // 2. Now safe to borrow keys and cache immutably together
                let keys = engine.key_mapping.get_all_keys();
                let computed_map = engine.get_cached_colors(); // New getter

                let mut colors_for_cache = Vec::with_capacity(keys.len());

                for &key in keys {
                    let color = computed_map.get(&key).copied().unwrap_or(Color::BLACK);
                    colors_for_cache.push(color);
                    scaled_colors.push((key, apply_brightness(color, brightness)));
                }

                // Cache the result
                perf_mgr.cache_effect(engine.effect(), elapsed, colors_for_cache, computation_time);

                // Record timing
                perf_mgr.record_timing(computation_time, Duration::from_micros(0));
            }
        } else {
            // No performance optimizations

            // 1. Force computation
            engine.compute();

            // 2. Borrow immutably
            let computed_map = engine.get_cached_colors();
            let keys = engine.key_mapping.get_all_keys();

            for &key in keys {
                let color = computed_map.get(&key).copied().unwrap_or(Color::BLACK);
                scaled_colors.push((key, apply_brightness(color, brightness)));
            }
        }

        scaled_colors
    }

    /// Get color for a specific key with brightness applied.
    pub fn get_key_color(&mut self, key: KeyId) -> Color {
        let color = self.engine.get_key_color(key);
        if (self.brightness - 1.0).abs() < f32::EPSILON {
            color
        } else {
            color.scale(self.brightness)
        }
    }

    /// Reset the effect timer.
    pub fn reset(&mut self) {
        self.engine.reset();
    }

    /// Get the current effect.
    pub fn effect(&self) -> &PerKeyEffect {
        self.engine.effect()
    }

    /// Get current performance statistics (if performance optimization is enabled).
    pub fn get_performance_stats(&self) -> Option<&crate::performance::PerformanceStats> {
        self.performance_manager.as_ref().map(|pm| pm.get_stats())
    }

    /// Get optimal frame time for current adaptive refresh rate.
    pub fn get_frame_time(&self) -> Option<Duration> {
        self.performance_manager.as_ref().map(|pm| pm.frame_time())
    }

    /// Force cleanup of performance caches.
    pub fn cleanup_performance_caches(&mut self) {
        if let Some(ref mut perf_mgr) = self.performance_manager {
            perf_mgr.cleanup();
        }
    }
}

impl RgbController {
    /// Create a new RGB controller.
    pub fn new(zone_count: usize) -> Self {
        Self {
            engine: EffectEngine::new(Effect::default(), zone_count),
            brightness: 1.0,
            scaled_colors: Vec::with_capacity(zone_count),
        }
    }

    /// Set the lighting effect.
    pub fn set_effect(&mut self, effect: Effect) {
        self.engine.set_effect(effect);
    }

    /// Set brightness (0.0 to 1.0).
    pub fn set_brightness(&mut self, brightness: f32) {
        self.brightness = brightness.clamp(0.0, 1.0);
    }

    /// Get current brightness.
    pub fn brightness(&self) -> f32 {
        self.brightness
    }

    /// Get the current effect.
    pub fn effect(&self) -> &Effect {
        self.engine.effect()
    }

    /// Get the current timing mode.
    pub fn timing_mode(&self) -> TimingMode {
        self.engine.timing_mode()
    }

    /// Set the timing mode.
    pub fn set_timing_mode(&mut self, mode: TimingMode) {
        self.engine.set_timing_mode(mode);
    }

    /// Calculate frame budget for the current effect and timing mode.
    pub fn calculate_frame_budget(&self) -> Duration {
        self.engine.calculate_frame_budget()
    }

    /// [EXPERIMENTAL] Per-key colours of the current effect for a direct-frame keyboard, see
    /// [`EffectEngine::compute_keys`]. Brightness is applied by the keyboard when streaming: pass this
    /// controller's brightness for daemon frames, or use the saved device level for CLI streaming.
    pub fn compute_key_colors(&self, keys: &[u8]) -> Vec<(u8, Color)> {
        self.engine.compute_keys(keys)
    }

    /// Compute current colors with brightness applied.
    /// This method reuses an internal buffer to avoid allocations.
    #[inline]
    pub fn compute_colors(&mut self) -> &[Color] {
        let colors = self.engine.compute();

        // If brightness is 1.0, we can return the colors directly without scaling
        if (self.brightness - 1.0).abs() < f32::EPSILON {
            return colors;
        }

        // Apply brightness scaling reusing internal buffer
        self.scaled_colors.clear();
        self.scaled_colors
            .extend(colors.iter().map(|c| c.scale(self.brightness)));
        &self.scaled_colors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::key_mapping::KeyMappingDatabase;
    use crate::devices::product_ids;

    #[test]
    fn compute_keys_renders_each_key_at_its_position() {
        let keys = [0x29, 0x40, 0x4B, 0x2C, 0x87]; // Esc, F7, PgUp, Space, JIS Ro (not in the grid)
        let wave = |direction| Effect::Wave {
            colors: vec![Color::RED, Color::BLUE],
            speed: 0.0,
            direction,
        };

        let right = EffectEngine::new(wave(WaveDirection::RightToLeft), 0).compute_keys(&keys);
        assert_eq!(right.iter().map(|(u, _)| *u).collect::<Vec<_>>(), keys);
        // Right to left: PgUp (x = 1.0) starts the cycle, F7 (column 8 of 17) sits just past its blue stop.
        assert_eq!(right[2].1, Color::RED);
        let f7 = right[1].1;
        assert!(f7.b > 230 && f7.r < 20, "F7 {f7:?}");

        let gradient = Effect::Gradient {
            start: Color::BLACK,
            end: Color::WHITE,
        };
        let shades = EffectEngine::new(gradient, 0).compute_keys(&keys);
        assert_eq!(shades[0].1, Color::BLACK);
        assert_eq!(shades[2].1, Color::WHITE);
        assert_eq!(shades[4].1, Color::blend(Color::BLACK, Color::WHITE, 0.5));

        let breathing = Effect::Breathing {
            color: Color::GREEN,
            speed: 0.0,
        };
        let pulse = EffectEngine::new(breathing, 0).compute_keys(&keys);
        assert!(pulse.iter().all(|(_, c)| *c == pulse[0].1));
    }

    #[test]
    fn color_parse_takes_names_and_hex() {
        assert_eq!(Color::parse("RED"), Some(Color::RED));
        assert_eq!(Color::parse("off"), Some(Color::BLACK));
        assert_eq!(Color::parse("purple"), Some(Color::new(128, 0, 128)));
        assert_eq!(Color::parse("pink"), Some(Color::new(255, 192, 203)));
        assert_eq!(Color::parse("#ffa500"), Some(Color::ORANGE));
        assert_eq!(Color::parse("ffa500"), Some(Color::ORANGE));
        assert_eq!(Color::parse("ff80"), None);
        assert_eq!(Color::parse("teal"), None);
    }

    #[test]
    fn test_color_from_hex() {
        assert_eq!(Color::from_hex(0xFF0000), Color::new(255, 0, 0));
        assert_eq!(Color::from_hex(0x00FF00), Color::new(0, 255, 0));
        assert_eq!(Color::from_hex(0x0000FF), Color::new(0, 0, 255));
        assert_eq!(Color::from_hex(0xFFFFFF), Color::WHITE);
        assert_eq!(Color::from_hex(0x000000), Color::BLACK);
    }

    #[test]
    fn test_color_to_hex() {
        assert_eq!(Color::RED.to_hex(), 0xFF0000);
        assert_eq!(Color::GREEN.to_hex(), 0x00FF00);
        assert_eq!(Color::BLUE.to_hex(), 0x0000FF);
        assert_eq!(Color::WHITE.to_hex(), 0xFFFFFF);
        assert_eq!(Color::BLACK.to_hex(), 0x000000);
    }

    #[test]
    fn test_color_blend() {
        let blended = Color::blend(Color::RED, Color::BLUE, 0.5);
        assert_eq!(blended.r, 127);
        assert_eq!(blended.g, 0);
        assert_eq!(blended.b, 127);

        assert_eq!(Color::blend(Color::RED, Color::BLUE, 0.0), Color::RED);
        assert_eq!(Color::blend(Color::RED, Color::BLUE, 1.0), Color::BLUE);
    }

    #[test]
    fn test_color_scale() {
        let color = Color::new(200, 150, 100);
        let scaled = color.scale(0.5);
        assert_eq!(scaled.r, 100);
        assert_eq!(scaled.g, 75);
        assert_eq!(scaled.b, 50);
        assert_eq!(color.scale(0.0), Color::BLACK);
        assert_eq!(color.scale(1.0), color);
    }

    #[test]
    fn test_color_from_hsv() {
        let red = Color::from_hsv(0.0, 1.0, 1.0);
        assert!(red.r > 250 && red.g < 5 && red.b < 5);

        let green = Color::from_hsv(120.0, 1.0, 1.0);
        assert!(green.r < 5 && green.g > 250 && green.b < 5);

        let blue = Color::from_hsv(240.0, 1.0, 1.0);
        assert!(blue.r < 5 && blue.g < 5 && blue.b > 250);

        let gray = Color::from_hsv(0.0, 0.0, 0.5);
        assert_eq!(gray.r, gray.g);
        assert_eq!(gray.g, gray.b);
    }

    #[test]
    fn test_effect_engine_static() {
        let effect = Effect::Static { color: Color::RED };
        let mut engine = EffectEngine::new(effect, 5);
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        for color in colors {
            assert_eq!(*color, Color::RED);
        }
    }

    #[test]
    fn test_effect_engine_gradient() {
        let effect = Effect::Gradient {
            start: Color::RED,
            end: Color::BLUE,
        };
        let mut engine = EffectEngine::new(effect, 3);
        let colors = engine.compute();
        assert_eq!(colors.len(), 3);
        assert_eq!(colors[0], Color::RED);
        assert_eq!(colors[2], Color::BLUE);
        assert!(colors[1].r > 0 && colors[1].b > 0);
    }

    #[test]
    fn test_effect_engine_custom() {
        let custom_colors = vec![Color::RED, Color::GREEN, Color::BLUE];
        let effect = Effect::Custom { colors: custom_colors };
        let mut engine = EffectEngine::new(effect, 5);
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        assert_eq!(colors[0], Color::RED);
        assert_eq!(colors[1], Color::GREEN);
        assert_eq!(colors[2], Color::BLUE);
        assert_eq!(colors[3], Color::BLACK);
        assert_eq!(colors[4], Color::BLACK);
    }

    #[test]
    fn test_effect_engine_off() {
        let effect = Effect::Off;
        let mut engine = EffectEngine::new(effect, 5);
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        for color in colors {
            assert_eq!(*color, Color::BLACK);
        }
    }

    #[test]
    fn test_rgb_controller_brightness() {
        let mut controller = RgbController::new(3);
        controller.set_effect(Effect::Static {
            color: Color::new(200, 200, 200),
        });

        controller.set_brightness(1.0);
        let colors = controller.compute_colors();
        assert!(colors[0].r > 195 && colors[0].r <= 200);

        controller.set_brightness(0.5);
        let colors = controller.compute_colors();
        assert!(colors[0].r >= 95 && colors[0].r <= 105);

        controller.set_brightness(0.0);
        let colors = controller.compute_colors();
        assert_eq!(colors[0], Color::BLACK);
    }

    #[test]
    fn test_effect_engine_caching() {
        let effect = Effect::Static { color: Color::RED };
        let mut engine = EffectEngine::new(effect, 5);
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        for color in colors {
            assert_eq!(*color, Color::RED);
        }
    }

    /// Colours of a zone engine's first compute with `speed` 0, so only the effect shape matters, not the clock.
    fn zone_colors(effect: Effect, zones: usize) -> Vec<Color> {
        EffectEngine::new(effect, zones).compute().to_vec()
    }

    #[test]
    fn effect_engine_breathing_and_spectrum_at_rest() {
        let breathing = Effect::Breathing {
            color: Color::RED,
            speed: 0.0,
        };
        // sin(0) = 0, so half brightness on every zone.
        assert_eq!(zone_colors(breathing, 3), vec![Color::new(127, 0, 0); 3]);

        // Hue 0 is red.
        assert_eq!(zone_colors(Effect::Spectrum { speed: 0.0 }, 2), vec![Color::RED; 2]);
    }

    #[test]
    fn effect_engine_reactive_idles_at_a_fifth_of_the_colour() {
        let reactive = Effect::Reactive {
            color: Color::RED,
            duration: 1.0,
        };
        assert_eq!(zone_colors(reactive, 2), vec![Color::new(51, 0, 0); 2]);
    }

    #[test]
    fn effect_engine_saved_frame_renders_black() {
        assert_eq!(zone_colors(Effect::SavedFrame, 3), vec![Color::BLACK; 3]);
    }

    #[test]
    fn effect_engine_gradient_with_one_zone_is_its_start() {
        let gradient = Effect::Gradient {
            start: Color::RED,
            end: Color::BLUE,
        };
        assert_eq!(zone_colors(gradient, 1), vec![Color::RED]);
    }

    #[test]
    fn effect_engine_gradient_with_no_zones_is_empty() {
        let gradient = Effect::Gradient {
            start: Color::RED,
            end: Color::BLUE,
        };
        assert!(zone_colors(gradient, 0).is_empty());
    }

    #[test]
    fn effect_engine_wave_without_colours_is_black() {
        let wave = Effect::Wave {
            colors: vec![],
            speed: 1.0,
            direction: WaveDirection::LeftToRight,
        };
        assert_eq!(zone_colors(wave, 4), vec![Color::BLACK; 4]);
    }

    #[test]
    fn effect_engine_wave_directions() {
        let wave = |direction| Effect::Wave {
            colors: vec![Color::RED, Color::GREEN, Color::BLUE],
            speed: 0.0,
            direction,
        };
        let (r, mid) = (Color::RED, Color::new(0, 127, 127));
        let (rg, br) = (Color::new(63, 191, 0), Color::new(63, 0, 191));

        // Zone i sits at i / 4 of the cycle.
        assert_eq!(zone_colors(wave(WaveDirection::LeftToRight), 4), vec![r, rg, mid, br]);
        // Mirrored: zone i sits at 1 - i / 4, and zone 0 wraps to the start.
        assert_eq!(zone_colors(wave(WaveDirection::RightToLeft), 4), vec![r, br, mid, rg]);
        // Distance from the middle zone (2) and its complement agree on the symmetric 4-zone grid.
        assert_eq!(zone_colors(wave(WaveDirection::CenterOut), 4), vec![r, mid, r, mid]);
        assert_eq!(zone_colors(wave(WaveDirection::OutCenter), 4), vec![r, mid, r, mid]);

        // On 6 zones the two differ, and both are mirror images around the centre zone.
        let out = zone_colors(wave(WaveDirection::CenterOut), 6);
        let inward = zone_colors(wave(WaveDirection::OutCenter), 6);
        assert_eq!((out[1], out[2]), (out[5], out[4]));
        assert_eq!((inward[1], inward[2]), (inward[5], inward[4]));
        assert_ne!(out[2], inward[2]);
        assert_eq!((out[0], out[3]), (r, r));
        assert_eq!((inward[0], inward[3]), (r, r));
    }

    /// Five keys at known positions: A (0.4, 0.0), W (0.6, 0.0), 1 (0.0, 0.2), F1 (0.8, 0.8), Up (0.2, 0.4).
    fn five_key_mapping() -> KeyMapping {
        use crate::devices::key_mapping::{KeyAddress, KeyboardLayout};

        let mut mapping = KeyMapping::new(0, KeyboardLayout::TenKeyLess, "test".to_string(), Vec::new());
        for (key, hid) in [
            (KeyId::A, 0x04),
            (KeyId::W, 0x1A),
            (KeyId::Key1, 0x1E),
            (KeyId::F1, 0x3A),
            (KeyId::ArrowUp, 0x52),
        ] {
            mapping.add_key(key, KeyAddress::new(hid));
        }
        mapping
    }

    fn apply(effect: &PerKeyEffect, key: KeyId, elapsed_secs: f32) -> Color {
        let mut color = Color::new(9, 9, 9); // proves the effect overwrites it
        let reactive = HashMap::new();
        PerKeyEffectEngine::apply_effect_static(effect, key, &mut color, &five_key_mapping(), &reactive, elapsed_secs);
        color
    }

    /// Channels within 2 of the expected colour (truncation and f32 noise).
    fn assert_near(actual: Color, expected: Color, what: &str) {
        let close = |a: u8, b: u8| a.abs_diff(b) <= 2;
        assert!(
            close(actual.r, expected.r) && close(actual.g, expected.g) && close(actual.b, expected.b),
            "{what}: {actual:?}, expected {expected:?}"
        );
    }

    #[test]
    fn key_position_follows_hid_row_and_column() {
        let pos = PerKeyEffectEngine::get_key_position_static;
        // (hid code, x = last digit / 10, y = row / 5)
        for (hid, x, y) in [
            (0x04, 0.4, 0.0), // letters: row 0
            (0x1D, 0.9, 0.0),
            (0x1E, 0.0, 0.2), // number row
            (0x28, 0.0, 0.4), // enter row
            (0x30, 0.8, 0.6), // bottom row
            (0x36, 0.4, 0.8), // function area
            (0xFF, 0.5, 0.4), // anything else sits in the middle row
        ] {
            let (px, py) = pos(hid);
            assert!(
                (px - x).abs() < 1e-6 && (py - y).abs() < 1e-6,
                "hid {hid:#04x}: ({px}, {py}), expected ({x}, {y})"
            );
        }
    }

    #[test]
    fn per_key_static_breathing_spectrum_and_off() {
        let key = KeyId::W;
        assert_eq!(
            apply(&PerKeyEffect::Static { color: Color::BLUE }, key, 5.0),
            Color::BLUE
        );
        assert_eq!(apply(&PerKeyEffect::Off, key, 5.0), Color::BLACK);

        let breathing = PerKeyEffect::Breathing {
            color: Color::RED,
            speed: 1.0,
        };
        assert_eq!(apply(&breathing, key, 0.0), Color::new(127, 0, 0)); // sin 0
        assert_eq!(apply(&breathing, key, 0.25), Color::RED); // sine peak
        assert_eq!(apply(&breathing, key, 0.75), Color::BLACK); // sine trough

        let spectrum = PerKeyEffect::Spectrum { speed: 1.0 };
        assert_eq!(apply(&spectrum, key, 0.0), Color::RED); // hue 0
        assert_eq!(apply(&spectrum, key, 0.5), Color::CYAN); // hue 180
    }

    #[test]
    fn per_key_wave_directions() {
        let wave = |direction| PerKeyEffect::Wave {
            colors: vec![Color::RED, Color::GREEN, Color::BLUE],
            speed: 0.0,
            direction,
        };
        for (direction, key, expected) in [
            (KeyWaveDirection::LeftToRight, KeyId::A, Color::new(0, 204, 51)),
            (KeyWaveDirection::LeftToRight, KeyId::Key1, Color::RED), // x = 0
            (KeyWaveDirection::RightToLeft, KeyId::A, Color::new(0, 51, 204)),
            (KeyWaveDirection::TopToBottom, KeyId::W, Color::RED), // y = 0
            (KeyWaveDirection::TopToBottom, KeyId::F1, Color::new(102, 0, 153)),
            (KeyWaveDirection::BottomToTop, KeyId::F1, Color::new(102, 153, 0)),
            (KeyWaveDirection::Diagonal, KeyId::F1, Color::new(102, 0, 153)),
            (KeyWaveDirection::Diagonal, KeyId::A, Color::new(102, 153, 0)),
            (KeyWaveDirection::CenterOut, KeyId::W, Color::new(0, 120, 135)),
            (KeyWaveDirection::OutCenter, KeyId::W, Color::new(0, 135, 120)),
        ] {
            assert_near(
                apply(&wave(direction), key, 0.0),
                expected,
                &format!("{direction:?} {key:?}"),
            );
        }
    }

    #[test]
    fn per_key_wave_moves_with_time_and_handles_gaps() {
        let wave = PerKeyEffect::Wave {
            colors: vec![Color::RED, Color::BLUE],
            speed: 1.0,
            direction: KeyWaveDirection::LeftToRight,
        };
        // Key1 sits at x = 0: red at t = 0, half a cycle on it is blue.
        assert_eq!(apply(&wave, KeyId::Key1, 0.0), Color::RED);
        assert_eq!(apply(&wave, KeyId::Key1, 0.5), Color::BLUE);

        // A key the board does not have, and an empty palette, are dark.
        assert_eq!(apply(&wave, KeyId::Space, 0.0), Color::BLACK);
        let empty = PerKeyEffect::Wave {
            colors: vec![],
            speed: 1.0,
            direction: KeyWaveDirection::LeftToRight,
        };
        assert_eq!(apply(&empty, KeyId::W, 0.0), Color::BLACK);
    }

    #[test]
    fn per_key_ripple_from_the_centre_of_the_board() {
        let ripple = PerKeyEffect::Ripple {
            color: Color::RED,
            speed: 1.0,
            center_keys: vec![],
        };
        // W is 0.51 from the centre, so the ring reaches it at t = 1.53; 2.0 s is on the ring, 3.0 s past it.
        let lit = apply(&ripple, KeyId::W, 2.0);
        assert!(lit.r >= 250 && lit.g == 0 && lit.b == 0, "{lit:?}");
        assert_eq!(apply(&ripple, KeyId::W, 3.0), Color::BLACK);
        // A key the board does not have never lights.
        assert_eq!(apply(&ripple, KeyId::Space, 2.0), Color::BLACK);
    }

    #[test]
    fn per_key_ripple_from_chosen_keys() {
        let ripple = PerKeyEffect::Ripple {
            color: Color::RED,
            speed: 1.0,
            center_keys: vec![KeyId::W],
        };
        // The origin key peaks first (sin(pi / 2) at t = 0.5); a key further away is still on its way up.
        assert_eq!(apply(&ripple, KeyId::W, 0.5), Color::RED);
        let far = apply(&ripple, KeyId::F1, 0.5);
        assert!(far.r > 200 && far.r < 255 && far.g == 0 && far.b == 0, "{far:?}");
        // Past the first half cycle the ring has left the origin key.
        assert_eq!(apply(&ripple, KeyId::W, 1.5), Color::BLACK);
    }

    #[test]
    fn per_key_reactive_highlights_active_and_triggered_keys() {
        let reactive_effect = PerKeyEffect::Reactive {
            base_color: Color::BLUE,
            highlight_color: Color::WHITE,
            duration: 1.0,
            active_keys: vec![KeyId::A],
        };
        let triggered = HashMap::from([(KeyId::W, 0.5)]);
        let mapping = five_key_mapping();
        let colour_of = |key| {
            let mut color = Color::BLACK;
            PerKeyEffectEngine::apply_effect_static(&reactive_effect, key, &mut color, &mapping, &triggered, 0.0);
            color
        };
        assert_eq!(colour_of(KeyId::A), Color::WHITE);
        assert_eq!(colour_of(KeyId::W), Color::WHITE);
        assert_eq!(colour_of(KeyId::F1), Color::BLUE);
    }

    #[test]
    fn per_key_gradient_directions() {
        let gradient = |direction| PerKeyEffect::Gradient {
            start: Color::BLACK,
            end: Color::WHITE,
            direction,
        };
        let grey = |v: u8| Color::new(v, v, v);
        for (direction, key, expected) in [
            (GradientDirection::Horizontal, KeyId::Key1, grey(0)), // x = 0
            (GradientDirection::Horizontal, KeyId::W, grey(153)),  // x = 0.6
            (GradientDirection::Vertical, KeyId::W, grey(0)),      // y = 0
            (GradientDirection::Vertical, KeyId::F1, grey(204)),   // y = 0.8
            (GradientDirection::Diagonal, KeyId::A, grey(51)),     // (0.4 + 0) / 2
            (GradientDirection::Diagonal, KeyId::F1, grey(204)),   // (0.8 + 0.8) / 2
            (GradientDirection::Radial, KeyId::W, grey(130)),      // 0.51 from the centre
            (GradientDirection::Radial, KeyId::F1, grey(108)),     // 0.42 from the centre
        ] {
            assert_near(
                apply(&gradient(direction), key, 0.0),
                expected,
                &format!("{direction:?} {key:?}"),
            );
        }
        assert_eq!(
            apply(&gradient(GradientDirection::Horizontal), KeyId::Space, 0.0),
            Color::BLACK
        );
    }

    #[test]
    fn per_key_custom_and_game_zone() {
        let custom = PerKeyEffect::Custom {
            key_colors: HashMap::from([(KeyId::W, Color::GREEN)]),
        };
        assert_eq!(apply(&custom, KeyId::W, 0.0), Color::GREEN);
        assert_eq!(apply(&custom, KeyId::A, 0.0), Color::BLACK);

        let zones = PerKeyEffect::GameZone {
            wasd_color: Color::RED,
            arrow_keys_color: Color::GREEN,
            function_keys_color: Color::BLUE,
            number_row_color: Color::YELLOW,
            default_color: Color::WHITE,
        };
        for (key, expected) in [
            (KeyId::W, Color::RED),
            (KeyId::A, Color::RED),
            (KeyId::ArrowUp, Color::GREEN),
            (KeyId::F1, Color::BLUE),
            (KeyId::Key1, Color::YELLOW),
            (KeyId::Space, Color::WHITE),
        ] {
            assert_eq!(apply(&zones, key, 0.0), expected, "{key:?}");
        }
    }

    #[test]
    fn per_key_engine_compute_fills_every_key() {
        let mut engine = PerKeyEffectEngine::new(PerKeyEffect::Static { color: Color::RED }, five_key_mapping());
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        assert!(colors.values().all(|&c| c == Color::RED));
    }

    #[test]
    fn per_key_engine_compute_renders_a_non_static_effect_then_updates_in_place() {
        let custom = |color| PerKeyEffect::Custom {
            key_colors: HashMap::from([(KeyId::W, color)]),
        };
        let mut engine = PerKeyEffectEngine::new(custom(Color::GREEN), five_key_mapping());

        // First run builds the map through the per-key path.
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        assert_eq!(colors[&KeyId::W], Color::GREEN);
        assert_eq!(colors[&KeyId::A], Color::BLACK);

        // set_effect resets the cache clock, so the next compute rewrites the existing entries.
        engine.set_effect(custom(Color::BLUE));
        let colors = engine.compute();
        assert_eq!(colors.len(), 5);
        assert_eq!(colors[&KeyId::W], Color::BLUE);
        assert_eq!(colors[&KeyId::A], Color::BLACK);
        assert_eq!(engine.get_key_color(KeyId::W), Color::BLUE);
        assert_eq!(engine.get_key_color(KeyId::Space), Color::BLACK); // not on this board
    }

    #[test]
    fn per_key_engine_reactive_highlight_expires() {
        let mut engine = PerKeyEffectEngine::new(
            PerKeyEffect::Reactive {
                base_color: Color::BLUE,
                highlight_color: Color::WHITE,
                duration: 0.001,
                active_keys: vec![],
            },
            five_key_mapping(),
        );
        engine.trigger_reactive(&[KeyId::W], 0.001);

        // The first compute has no elapsed time, so the trigger is still live.
        let colors = engine.compute();
        assert_eq!(colors[&KeyId::W], Color::WHITE);
        assert_eq!(colors[&KeyId::A], Color::BLUE);

        // Past the 16 ms cache window the 1 ms trigger has run out.
        std::thread::sleep(Duration::from_millis(40));
        let colors = engine.compute();
        assert_eq!(colors[&KeyId::W], Color::BLUE);
    }

    #[test]
    fn controller_compute_key_colors_applies_brightness_in_key_order() {
        let mapping = five_key_mapping();
        let keys = mapping.get_all_keys().to_vec();
        let mut controller = PerKeyRgbController::new(mapping);
        controller.set_effect(PerKeyEffect::Static { color: Color::RED });

        let frame = controller.compute_key_colors().to_vec();
        assert_eq!(frame, keys.iter().map(|&k| (k, Color::RED)).collect::<Vec<_>>());

        controller.set_brightness(0.5);
        let frame = controller.compute_key_colors().to_vec();
        assert_eq!(
            frame,
            keys.iter().map(|&k| (k, Color::new(127, 0, 0))).collect::<Vec<_>>()
        );

        controller.set_brightness(0.0);
        assert!(controller.compute_key_colors().iter().all(|(_, c)| *c == Color::BLACK));
    }

    #[test]
    fn controller_compute_key_colors_keeps_each_keys_own_colour() {
        let mut controller = PerKeyRgbController::new(five_key_mapping());
        controller.set_effect(PerKeyEffect::Custom {
            key_colors: HashMap::from([(KeyId::W, Color::RED), (KeyId::A, Color::BLUE)]),
        });
        let frame = controller.compute_key_colors().to_vec();
        assert_eq!(frame.len(), 5);
        for (key, color) in frame {
            let expected = match key {
                KeyId::W => Color::RED,
                KeyId::A => Color::BLUE,
                _ => Color::BLACK,
            };
            assert_eq!(color, expected, "{key:?}");
        }
    }

    #[test]
    fn controller_with_performance_manager_caches_and_scales() {
        let mapping = five_key_mapping();
        let keys = mapping.get_all_keys().to_vec();
        let mut controller = PerKeyRgbController::new_with_performance(mapping);
        controller.set_effect(PerKeyEffect::Static { color: Color::RED });
        controller.set_brightness(0.5);

        // The first frame is always a cache miss: it computes the frame and records one timing.
        let first = controller.compute_key_colors().to_vec();
        assert_eq!(
            first,
            keys.iter().map(|&k| (k, Color::new(127, 0, 0))).collect::<Vec<_>>()
        );
        assert_eq!(
            controller.get_performance_stats().map(|s| s.total_computations),
            Some(1)
        );

        // Later frames are hits or misses depending on the clock, but never change the picture.
        for _ in 0..20 {
            assert_eq!(controller.compute_key_colors().to_vec(), first);
        }

        controller.disable_performance_optimization();
        assert!(controller.get_performance_stats().is_none());
        assert_eq!(controller.compute_key_colors().to_vec(), first);
    }

    #[test]
    #[ignore]
    fn test_per_key_performance_benchmark() {
        let db = KeyMappingDatabase::new();
        if let Some(mapping) = db.get_mapping(product_ids::APEX_PRO_TKL_2023) {
            let mut controller = PerKeyRgbController::new(mapping.clone());
            controller.set_effect(PerKeyEffect::Wave {
                colors: vec![Color::RED, Color::BLUE],
                speed: 1.0,
                direction: KeyWaveDirection::LeftToRight,
            });

            let start = std::time::Instant::now();
            let iterations = 10000;
            for _ in 0..iterations {
                let _ = controller.compute_key_colors();
            }
            let elapsed = start.elapsed();
            println!("{} iterations took {:?}", iterations, elapsed);
            println!("Average time per iteration: {:?}", elapsed / iterations);
        }
    }
}
